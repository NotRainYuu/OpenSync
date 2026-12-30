// 测试用的小窗口：几种常见的控件，按了会把结果写在标题和标签上。
using System;
using System.Drawing;
using System.Windows.Forms;

// 不让别人直接改它的字，只能一个一个打进去
class Typed : RichTextBox
{
    protected override void WndProc(ref Message m)
    {
        if (m.Msg == 0x0C || m.Msg == 0x461) { m.Result = (IntPtr)1; return; }
        base.WndProc(ref m);
    }
}

// 像游戏那样自己画的界面，里面没有控件，只能认字
class Drawn : Form
{
    string big = "开始游戏";
    public Drawn(string title)
    {
        Text = title; ClientSize = new Size(460, 300); StartPosition = FormStartPosition.Manual; Location = new Point(260, 200); BackColor = Color.FromArgb(24, 30, 48);
    }
    protected override bool ShowWithoutActivation { get { return true; } }
    protected override void OnPaint(PaintEventArgs e)
    {
        using (var f = new Font("Microsoft YaHei UI", 20)) e.Graphics.DrawString(big, f, Brushes.White, 150, 60);
        using (var f = new Font("Microsoft YaHei UI", 12)) { e.Graphics.DrawString("Settings", f, Brushes.LightGray, 150, 140); e.Graphics.DrawString("金币 1280", f, Brushes.Gold, 20, 260); }
    }
    protected override void OnMouseDown(MouseEventArgs e) { if (new Rectangle(150, 60, 160, 45).Contains(e.Location)) { big = "第一关"; Invalidate(); } }
}

class TestWindow : Form
{
    int taps;
    [STAThread]
    static void Main(string[] a) { Application.EnableVisualStyles(); Application.Run(a[0].StartsWith("画") ? (Form)new Drawn(a[0]) : new TestWindow(a[0])); }
    protected override bool ShowWithoutActivation { get { return true; } }

    TestWindow(string title)
    {
        Text = title; Font = new Font("Microsoft YaHei UI", 9); ClientSize = new Size(460, 430);
        StartPosition = FormStartPosition.Manual; Location = new Point(200, 160);
        var said = new Label { Text = "还没保存", Left = 20, Top = 390, Width = 420, Name = "said" };
        var name = new TextBox { Left = 100, Top = 20, Width = 200, TabIndex = 1 };
        var pass = new TextBox { Left = 100, Top = 55, Width = 200, UseSystemPasswordChar = true, Text = "hunter2", AccessibleName = "密码", TabIndex = 3 };
        var keep = new CheckBox { Text = "记住我", Left = 100, Top = 88, Width = 100, TabIndex = 4 };
        var save = new Button { Text = "保存", Left = 320, Top = 18, Width = 110, Height = 30 };
        var ask = new Button { Text = "清空…", Left = 320, Top = 54, Width = 110, Height = 30 };
        var grey = new Button { Text = "不能点", Left = 320, Top = 90, Width = 110, Height = 30, Enabled = false };
        var tap = new Label { Text = "点我", Left = 20, Top = 125, Width = 200, BackColor = Color.LightYellow };
        var note = new Typed { Left = 20, Top = 155, Width = 200, Height = 220, AccessibleName = "正文", TabIndex = 5 };
        var other = new TextBox { Left = 240, Top = 125, Width = 190, AccessibleName = "别的", TabIndex = 6 };
        var list = new ListBox { Left = 240, Top = 155, Width = 190, Height = 220, AccessibleName = "清单" };
        for (int i = 1; i <= 120; i++) list.Items.Add("第 " + i + " 项");
        save.Click += delegate { said.Text = "已保存 " + name.Text; };
        ask.Click += delegate {
            if (MessageBox.Show(this, "确定要清空吗？清空以后找不回来。", "清空", MessageBoxButtons.OKCancel) == DialogResult.OK) { name.Text = ""; said.Text = "清空了"; Text = title + " 清空过"; }
        };
        tap.MouseClick += (s, e) => { taps++; tap.Text = "点了 " + taps + " 下 " + e.Button; };
        tap.MouseDoubleClick += delegate { tap.Text = "双击了"; };
        name.KeyDown += (s, e) => { if (e.KeyCode == Keys.Return) { said.Text = "回车 " + name.Text; e.SuppressKeyPress = true; } };
        // 打到一半光标被抢走
        note.TextChanged += delegate { if (note.Text.StartsWith("抢") && note.TextLength > 30) other.Focus(); };
        var menu = new MenuStrip { Dock = DockStyle.None, Left = 16, Top = 84, BackColor = Color.WhiteSmoke };
        var file = new ToolStripMenuItem("菜单");
        file.DropDownItems.Add("存一份", null, delegate { MessageBox.Show(this, "存好了。", "存一份"); said.Text = "存过一份"; });
        file.DropDownItems.Add("关掉");
        menu.Items.Add(file);
        KeyPreview = true;
        KeyDown += (s, e) => { if (e.KeyCode == Keys.Escape) said.Text = "收到 Esc"; };
        Controls.AddRange(new Control[] { new Label { Text = "姓名：", Left = 20, Top = 23, Width = 75 }, name, new Label { Text = "密码：", Left = 20, Top = 58, Width = 75 }, pass, keep, save, ask, grey, tap, note, other, list, said, menu });
    }
}
