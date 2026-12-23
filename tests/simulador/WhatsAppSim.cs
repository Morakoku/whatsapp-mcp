// Ventana que imita la estructura de accesibilidad de WhatsApp de escritorio: buscador,
// filas de chat, cabecera, mensajes, menú del mensaje y caja de texto. No se conecta a nada.
// Apunta en el archivo de WA_SIM_LOG lo que se habría enviado o borrado.
// (C# 5: lo compila el PowerShell que trae Windows.)
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Automation.Peers;
using System.Windows.Automation.Provider;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;

// Elemento con el tipo de control y el nombre que se quiera, como los de una página web.
class Piece : ContentControl {
    public AutomationControlType Kind;
    public string Label = "";
    public Action OnInvoke;
    public Piece(AutomationControlType kind, string label, Action invoke) {
        Kind = kind; Label = label; OnInvoke = invoke;
        Focusable = false;
        Background = Brushes.WhiteSmoke;
        Content = new TextBlock { Text = label, TextTrimming = TextTrimming.CharacterEllipsis, Margin = new Thickness(6) };
        MouseLeftButtonUp += delegate { if (OnInvoke != null) OnInvoke(); };
    }
    protected override AutomationPeer OnCreateAutomationPeer() { return new PiecePeer(this); }
}

class PiecePeer : FrameworkElementAutomationPeer, IInvokeProvider {
    readonly Piece piece;
    public PiecePeer(Piece p) : base(p) { piece = p; }
    protected override AutomationControlType GetAutomationControlTypeCore() { return piece.Kind; }
    protected override string GetNameCore() { return piece.Label; }
    protected override string GetClassNameCore() { return "Piece"; }
    protected override bool IsControlElementCore() { return true; }
    protected override bool IsContentElementCore() { return true; }
    public override object GetPattern(PatternInterface p) {
        return p == PatternInterface.Invoke && piece.OnInvoke != null ? this : base.GetPattern(p);
    }
    public void Invoke() { piece.Dispatcher.BeginInvoke(piece.OnInvoke); }
}

// Caja de texto que, como la de WhatsApp, no deja escribir por ValuePattern.
class Box : TextBox {
    protected override AutomationPeer OnCreateAutomationPeer() { return new BoxPeer(this); }
}

class BoxPeer : TextBoxAutomationPeer {
    public BoxPeer(TextBox t) : base(t) { }
    public override object GetPattern(PatternInterface p) {
        return p == PatternInterface.Value || p == PatternInterface.Text ? null : base.GetPattern(p);
    }
}

class Message { public string Text; public bool Own; public string Time; public string Status; }
class Chat { public string Name; public int Unread; public string Stamp; public List<Message> Messages = new List<Message>(); }

class Sim : Window {
    readonly List<Chat> chats = new List<Chat>();
    readonly StackPanel list = new StackPanel();
    readonly StackPanel header = new StackPanel { Orientation = Orientation.Horizontal, Height = 60 };
    readonly StackPanel body = new StackPanel { VerticalAlignment = VerticalAlignment.Bottom };
    readonly Border overlay = new Border { Visibility = Visibility.Collapsed, Width = 260, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center, Background = Brushes.White, BorderBrush = Brushes.Gray, BorderThickness = new Thickness(1) };
    readonly Box search = new Box { Height = 32, Margin = new Thickness(8) };
    readonly Box compose = new Box { MinHeight = 40, Margin = new Thickness(60, 8, 60, 8), AcceptsReturn = true, Visibility = Visibility.Collapsed };
    List<Chat> shown = new List<Chat>();
    Chat open;
    string quoted;
    int selected = -1;

    static void Log(string line) {
        var file = Environment.GetEnvironmentVariable("WA_SIM_LOG");
        if (!string.IsNullOrEmpty(file)) File.AppendAllText(file, line.Replace("\r\n", "\n").Replace("\n", "\\n") + "\n", new UTF8Encoding(false));
    }

    void Add(string name, int unread, string stamp, params string[] messages) {
        var c = new Chat { Name = name, Unread = unread, Stamp = stamp };
        foreach (var m in messages) {
            var own = m.StartsWith(">");
            c.Messages.Add(new Message { Text = m.TrimStart('>'), Own = own, Time = "10:05 AM", Status = own ? "Read" : null });
        }
        chats.Add(c);
    }

    public Sim() {
        Title = Environment.GetEnvironmentVariable("WA_SIM_TITLE") ?? "WhatsApp";
        Width = 1240; Height = 720; Left = 40; Top = 20;
        Add("Mariana López", 0, "10:20 AM", "¿a qué hora abren?");
        Add("Ana Ruiz", 2, "10:05 AM", "hola, ¿precio del ramo?", ">te paso el precio ahora", "gracias");
        Add("Ana", 0, "Yesterday", "este es otro contacto");
        Add("Анна Иванова", 0, "Friday", "привет");
        Add("Tienda 🌸", 1, "12/20/2026", "catálogo nuevo");
        for (var i = 1; i < 5; i++) Add("Cliente " + i, 0, "Monday", "mensaje " + i);

        var left = new DockPanel();
        DockPanel.SetDock(search, Dock.Top);
        left.Children.Add(search);
        left.Children.Add(list);
        var right = new DockPanel { Background = Brushes.Beige };
        DockPanel.SetDock(header, Dock.Top);
        DockPanel.SetDock(compose, Dock.Bottom);
        right.Children.Add(header);
        right.Children.Add(compose);
        right.Children.Add(body);
        var grid = new Grid();
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(38, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(62, GridUnitType.Star) });
        Grid.SetColumn(right, 1);
        Grid.SetColumnSpan(overlay, 2);
        grid.Children.Add(left); grid.Children.Add(right); grid.Children.Add(overlay);
        Content = grid;

        search.TextChanged += delegate { Filter(); };
        search.PreviewKeyDown += delegate(object s, KeyEventArgs e) {
            if (e.Key == Key.Down) { selected = Math.Min(selected + 1, shown.Count - 1); e.Handled = true; }
            if (e.Key == Key.Enter && selected >= 0) { Open(shown[selected]); e.Handled = true; }
        };
        compose.PreviewKeyDown += delegate(object s, KeyEventArgs e) {
            if (e.Key != Key.Enter) return;
            e.Handled = true;
            if ((Keyboard.Modifiers & ModifierKeys.Shift) != 0) {
                var at = compose.CaretIndex;
                compose.Text = compose.Text.Insert(at, "\n");
                compose.CaretIndex = at + 1;
            } else if (compose.Text.Trim() != "") {
                Log((quoted == null ? "ENVIADO|" : "RESPUESTA a " + quoted + "|") + open.Name + "|" + compose.Text);
                open.Messages.Add(new Message { Text = compose.Text, Own = true, Time = "10:30 AM", Status = "Delivered" });
                compose.Text = ""; quoted = null;
                Paint();
            }
        };
        PreviewKeyDown += delegate(object s, KeyEventArgs e) {
            if (e.Key != Key.Escape) return;
            if (overlay.Visibility == Visibility.Visible) CloseOverlay(); else quoted = null;
        };
        PreviewGotKeyboardFocus += delegate { Activate(); };
        Filter();
    }

    void CloseOverlay() { overlay.Visibility = Visibility.Collapsed; overlay.Child = null; }

    void OpenOverlay(AutomationControlType kind, string label, params Piece[] items) {
        var panel = new StackPanel();
        foreach (var i in items) panel.Children.Add(i);
        overlay.Child = new Piece(kind, label, null) { Content = panel };
        overlay.Visibility = Visibility.Visible;
    }

    void Filter() {
        // WhatsApp quita el nombre del buscador cuando tiene texto.
        AutomationProperties.SetName(search, search.Text == "" ? "Search or start a new chat" : "");
        var q = search.Text.Trim().ToLowerInvariant();
        shown = chats.Where(c => c.Name.ToLowerInvariant().Contains(q)).ToList();
        selected = -1;
        list.Children.Clear();
        foreach (var chat in shown) {
            var c = chat;
            var label = (c.Unread > 0 ? c.Unread + " unread messages " : "") + c.Name + " " + c.Stamp + " " + c.Messages.Last().Text;
            list.Children.Add(new Piece(AutomationControlType.DataItem, label, delegate { Open(c); }) { Height = 44 });
        }
    }

    void Open(Chat c) {
        open = c; c.Unread = 0; quoted = null;
        header.Children.Clear();
        header.Children.Add(new TextBlock { Text = c.Name, FontSize = 18, Margin = new Thickness(16) });
        header.Children.Add(new Piece(AutomationControlType.Button, "Search", delegate { }));
        header.Children.Add(new Piece(AutomationControlType.Button, "Menu", delegate { }));
        AutomationProperties.SetName(compose, "Type a message to " + c.Name);
        compose.Visibility = Visibility.Visible;
        compose.Text = "";
        Paint();
        compose.Focus();
    }

    void Paint() {
        body.Children.Clear();
        foreach (var message in open.Messages) {
            var m = message;
            var side = m.Own ? HorizontalAlignment.Right : HorizontalAlignment.Left;
            var p = new Piece(AutomationControlType.Group, m.Text.Replace("\n", " ") + " " + m.Time, null) { HorizontalAlignment = side, Width = 260, Margin = new Thickness(30, 6, 30, 0) };
            p.MouseRightButtonUp += delegate { Menu(m); };
            body.Children.Add(p);
            if (m.Status != null) body.Children.Add(new Piece(AutomationControlType.Group, m.Status, null) { HorizontalAlignment = side, Margin = new Thickness(30, 0, 30, 0) });
        }
    }

    void Menu(Message m) {
        OpenOverlay(AutomationControlType.Menu, "Menu",
            new Piece(AutomationControlType.MenuItem, "Reply", delegate { CloseOverlay(); quoted = m.Text; compose.Focus(); }),
            new Piece(AutomationControlType.MenuItem, "Delete", delegate {
                CloseOverlay();
                OpenOverlay(AutomationControlType.Pane, "Delete message?",
                    new Piece(AutomationControlType.Button, "Delete for everyone", delegate { CloseOverlay(); Log("BORRADO|" + open.Name + "|" + m.Text); open.Messages.Remove(m); Paint(); }),
                    new Piece(AutomationControlType.Button, "Cancel", delegate { CloseOverlay(); }));
            }));
    }

    [STAThread]
    static void Main() { new Application().Run(new Sim()); }
}
