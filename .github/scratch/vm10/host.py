#!/usr/bin/env python3
"""Starts a virtual machine, prints what it says on its serial port, and takes a
picture of its screen, from outside, when it asks for one.

A picture taken here is what a monitor would show: Windows cannot leave a window
out of it, as it does with a window that is excluded from capture."""
import base64, glob, io, json, os, shutil, socket, subprocess, sys, time

WORK = os.environ.get("VM_WORK", "/tmp/vm")
ISO, EXTRA = sys.argv[1:3]
STAGES = sys.argv[3].split(",") if len(sys.argv) > 3 else ["1", "2"]
DISK, VARS = f"{WORK}/disk.qcow2", f"{WORK}/vars.fd"
os.makedirs(WORK, exist_ok=True)


def say(line):
    print(f"[{time.strftime('%H:%M:%S', time.gmtime())}] {line}", flush=True)


def firmware():
    for code, blank in (("OVMF_CODE_4M.secboot.fd", "OVMF_VARS_4M.ms.fd"), ("OVMF_CODE_4M.ms.fd", "OVMF_VARS_4M.ms.fd"), ("OVMF_CODE_4M.fd", "OVMF_VARS_4M.fd")):
        if os.path.exists(f"/usr/share/OVMF/{code}") and os.path.exists(f"/usr/share/OVMF/{blank}"):
            return f"/usr/share/OVMF/{code}", f"/usr/share/OVMF/{blank}"
    raise SystemExit("no firmware: " + " ".join(glob.glob("/usr/share/OVMF/*")))


class Machine:
    def __init__(self, tpm, first=False):
        for name in ("qmp", "serial"):
            if os.path.exists(f"{WORK}/{name}"):
                os.remove(f"{WORK}/{name}")
        code, blank = firmware()
        if first:
            shutil.copy(blank, VARS)
            subprocess.run(["qemu-img", "create", "-q", "-f", "qcow2", DISK, "70G"], check=True)
        args = [
            "qemu-system-x86_64", "-name", "walker", "-machine", "q35,accel=kvm,smm=on",
            "-global", "driver=cfi.pflash01,property=secure,value=on",
            "-cpu", "host,hv-relaxed=on,hv-vapic=on,hv-spinlocks=0x1fff,hv-vpindex=on,hv-synic=on,hv-stimer=on,hv-time=on",
            "-smp", "4", "-m", "7168",
            "-drive", f"if=pflash,format=raw,unit=0,readonly=on,file={code}",
            "-drive", f"if=pflash,format=raw,unit=1,file={VARS}",
            "-drive", f"file={DISK},if=none,id=hd,format=qcow2,cache=unsafe,discard=unmap",
            "-device", "ide-hd,drive=hd,bus=ide.0,bootindex=1,rotation_rate=1",
            "-drive", f"file={ISO},if=none,id=cd0,media=cdrom,readonly=on",
            "-device", "ide-cd,drive=cd0,bus=ide.1,bootindex=2",
            "-drive", f"file={EXTRA},if=none,id=cd1,media=cdrom,readonly=on",
            "-device", "ide-cd,drive=cd1,bus=ide.2",
            "-device", "VGA,edid=on,xres=1280,yres=800",
            "-nic", "none", "-rtc", "base=utc", "-display", "none",
            "-serial", f"unix:{WORK}/serial,server=on,wait=off",
            "-qmp", f"unix:{WORK}/qmp,server=on,wait=off",
        ]
        self.chip = None
        if tpm:
            state = f"{WORK}/tpm-{tpm}"
            if not os.path.isdir(state):
                os.makedirs(state)
                made = subprocess.run(["swtpm_setup", "--tpm2", "--tpmstate", state, "--overwrite"], capture_output=True, text=True)
                say(f"TPM {tpm} made: {made.returncode} {made.stderr.strip()[-300:]}")
            plug = f"{WORK}/tpm.sock"
            if os.path.exists(plug):
                os.remove(plug)
            self.chip = subprocess.Popen(["swtpm", "socket", "--tpm2", "--tpmstate", f"dir={state}", "--ctrl", f"type=unixio,path={plug}", "--terminate"])
            for _ in range(50):
                if os.path.exists(plug):
                    break
                time.sleep(0.1)
            args += ["-chardev", f"socket,id=chip,path={plug}", "-tpmdev", "emulator,id=tpm0,chardev=chip", "-device", "tpm-crb,tpmdev=tpm0"]
        self.log = open(f"{WORK}/qemu.log", "a")
        self.box = subprocess.Popen(args, stdout=self.log, stderr=self.log)
        self.qmp = self.plug_in("qmp")
        self.lines = self.qmp.makefile("rw", encoding="utf-8")
        self.lines.readline()
        self.do("qmp_capabilities")
        self.serial = self.plug_in("serial")
        self.rest = b""
        self.shots = 0

    def plug_in(self, name):
        for _ in range(100):
            if self.box.poll() is not None:
                raise SystemExit("the machine did not start:\n" + open(f"{WORK}/qemu.log").read()[-3000:])
            try:
                s = socket.socket(socket.AF_UNIX)
                s.connect(f"{WORK}/{name}")
                return s
            except OSError:
                time.sleep(0.1)
        raise SystemExit(f"no {name}")

    def do(self, command, **arguments):
        self.lines.write(json.dumps({"execute": command, "arguments": arguments}) + "\n")
        self.lines.flush()
        while True:
            answer = json.loads(self.lines.readline() or '{"error": "gone"}')
            if "return" in answer or "error" in answer:
                return answer

    def press(self, *keys):
        self.do("send-key", keys=[{"type": "qcode", "data": k} for k in keys])

    def picture(self, name, small=False):
        path = f"{WORK}/shot.png"
        answer = self.do("screendump", filename=path, format="png")
        if "error" in answer:
            say(f"no picture {name}: {answer['error']}")
            return
        data = open(path, "rb").read()
        try:
            from PIL import Image
            im = Image.open(io.BytesIO(data)).convert("RGB")
            out = io.BytesIO()
            if small:
                im.resize((im.width // 2, im.height // 2)).save(out, "PNG", optimize=True)
            else:
                im.save(out, "PNG", optimize=True)
            data = out.getvalue()
        except ImportError:
            pass
        text = base64.b64encode(data).decode()
        print(f"SHOT {name} begin")
        for i in range(0, len(text), 4000):
            print("SHOT " + text[i:i + 4000])
        print(f"SHOT {name} end", flush=True)

    def line(self, seconds):
        """The next line from the serial port, or None."""
        end = time.time() + seconds
        while b"\n" not in self.rest:
            left = end - time.time()
            if left <= 0:
                return None
            self.serial.settimeout(left)
            try:
                got = self.serial.recv(65536)
            except (TimeoutError, socket.timeout):
                return None
            except OSError:
                got = b""
            if not got:
                time.sleep(0.2)
                if self.box.poll() is not None:
                    return None
            self.rest += got
        one, self.rest = self.rest.split(b"\n", 1)
        return one.decode("utf-8", "replace").strip("\r\x00 ")

    def speaks(self, seconds):
        """Whether the firmware says anything on the serial port; it is kept."""
        end = time.time() + seconds
        while time.time() < end and self.box.poll() is None:
            self.serial.settimeout(1)
            try:
                self.rest += self.serial.recv(65536)
            except (TimeoutError, socket.timeout):
                continue
            if self.rest:
                return True
        return False

    def start_from_the_disc(self):
        """The disc of Windows starts only if a key is pressed while it asks for one.
        Some ask on the screen alone, so keys are pressed from the first word of the
        firmware on, until it would have given up."""
        for _ in range(8):
            seen, self.rest, end = self.rest, b"", time.time() + 25
            while time.time() < end and b"No bootable option" not in seen:
                self.press("ret")
                self.serial.settimeout(0.4)
                try:
                    seen += self.serial.recv(65536)
                except (TimeoutError, socket.timeout):
                    pass
            if b"No bootable option" not in seen:
                say("the disc has started")
                return
            say("the firmware found nothing to start, once more")
            self.do("system_reset")
        self.picture("the-disc-does-not-start")
        raise SystemExit("the disc does not start")

    def unplug(self):
        self.box.kill()
        self.box.wait()
        if self.chip:
            try:
                self.chip.wait(10)
            except subprocess.TimeoutExpired:
                self.chip.kill()

    def until(self, word, minutes, progress=4):
        """Prints what the machine says until it says `word`; whether it did."""
        end, look, looks = time.time() + 60 * minutes, time.time() + 60 * progress, 0
        while time.time() < end:
            one = self.line(5)
            if one is None:
                if self.box.poll() is not None:
                    say("the machine has gone off")
                    return False
                if time.time() > look:
                    looks += 1
                    self.picture(f"waiting-for-{word.replace(' ', '-')}-{looks}", small=True)
                    look = time.time() + 60 * progress
                continue
            look = time.time() + 60 * progress
            if one.startswith("PICTURE "):
                self.picture(one[8:].strip())
                self.serial.sendall(b"ok\n")
            elif one.startswith("PRESS "):
                self.press(*one[6:].split())
                self.serial.sendall(b"ok\n")
            elif one.startswith("TYPE "):
                for c in one[5:].strip():
                    key = {"-": "minus", " ": "spc"}.get(c, c.lower())
                    self.press(*(["shift", key] if c.isupper() else [key]))
                    time.sleep(0.12)
                self.serial.sendall(b"ok\n")
            else:
                say(one)
                if one.startswith(word):
                    return True
        say(f"no '{word}' after {minutes} minutes")
        self.picture(f"no-{word.replace(' ', '-')}")
        return False

    def off(self, minutes=4):
        """Waits for the machine to shut itself down."""
        end = time.time() + 60 * minutes
        while self.box.poll() is None and time.time() < end:
            self.line(1)
        if self.box.poll() is None:
            say("it does not shut down; the plug is pulled")
            self.picture("does-not-shut-down", small=True)
            self.box.kill()
            self.box.wait()
        if self.chip:
            try:
                self.chip.wait(10)
            except subprocess.TimeoutExpired:
                self.chip.kill()


def start(tpm, first=False):
    """A machine whose firmware runs: now and then one hangs before its first word."""
    for n in range(1, 7):
        m = Machine(tpm, first)
        if m.speaks(60):
            return m
        say(f"the firmware says nothing, start {n}")
        m.picture("silent-firmware", small=True)
        m.unplug()
    raise SystemExit("no machine starts")


def install():
    say("the installation starts")
    m = start("a", first=True)
    m.start_from_the_disc()
    ok = m.until("STAGE installed", 75, progress=5)
    if not ok:
        raise SystemExit("not installed")
    m.off()


# What each later start is for, and the TPM that is in the machine then.
CHIP = {"1": "a", "2": "a", "3": None, "4": "a", "5": "b", "6": "a", "7": "a"}
install()
for stage in STAGES:
    say(f"start {stage}, TPM {CHIP[stage]}")
    m = start(CHIP[stage])
    m.until(f"STAGE {stage} done", 60)
    m.off()
say("the end")
