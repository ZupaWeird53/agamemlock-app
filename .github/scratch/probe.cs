// A packaged program with one window that writes down what Windows tells it.
using System;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Windows.Forms;
class Probe : Form {
  [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern int RegisterApplicationRestart(string args, int flags);
  static FileStream file; static readonly object gate = new object();
  static void Log(string s) {
    lock (gate) { var b = Encoding.UTF8.GetBytes(DateTime.UtcNow.ToString("HH:mm:ss.fff") + " " + Process.GetCurrentProcess().Id + " " + s + "\r\n"); file.Write(b, 0, b.Length); file.Flush(true); }
  }
  protected override void WndProc(ref Message m) {
    string name = null;
    switch (m.Msg) {
      case 0x02: name = "WM_DESTROY"; break;
      case 0x10: name = "WM_CLOSE"; break;
      case 0x11: name = "WM_QUERYENDSESSION"; break;
      case 0x16: name = "WM_ENDSESSION"; break;
      case 0x1C: name = "WM_ACTIVATEAPP"; break;
      case 0x112: name = "WM_SYSCOMMAND"; break;
    }
    if (name != null) Log(name + " wparam " + m.WParam.ToInt64().ToString("x") + " lparam " + m.LParam.ToInt64().ToString("x"));
    if (m.Msg == 0x11) { m.Result = (IntPtr)1; return; }
    if (m.Msg == 0x16) { if (m.WParam != IntPtr.Zero) { Thread.Sleep(1500); Log("still running 1.5 s into WM_ENDSESSION"); } m.Result = IntPtr.Zero; return; }
    if (m.Msg == 0x10) return;
    base.WndProc(ref m);
  }
  [STAThread] static void Main(string[] args) {
    file = new FileStream(@"C:\probe\log.txt", FileMode.Append, FileAccess.Write, FileShare.ReadWrite);
    string mode = File.Exists(@"C:\probe\mode.txt") ? File.ReadAllText(@"C:\probe\mode.txt").Trim() : "plain";
    Log("started, mode " + mode + ", arguments [" + string.Join(" ", args) + "], " + typeof(Probe).Assembly.Location);
    if (mode.StartsWith("restart")) Log("RegisterApplicationRestart " + mode.Substring(7) + ": 0x" + RegisterApplicationRestart("again", int.Parse(mode.Substring(7))).ToString("x"));
    AppDomain.CurrentDomain.ProcessExit += delegate { Log("the process exits by itself"); };
    var alive = new Thread(delegate() { while (true) { try { File.WriteAllText(@"C:\probe\alive.txt", DateTime.UtcNow.ToString("HH:mm:ss.fff")); } catch (IOException) { } Thread.Sleep(50); } });
    alive.IsBackground = true; alive.Start();
    Application.Run(new Probe { Text = "Probe", Width = 400, Height = 300 });
    Log("the message loop ended");
  }
}
