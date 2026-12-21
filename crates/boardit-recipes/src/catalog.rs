//! The recipes themselves, grouped by the tab that uses them.

use crate::{Kind, Param, Recipe, Risk};

const fn p(name: &'static str, kind: Kind) -> Param {
    Param {
        name,
        kind,
        default: None,
    }
}

const fn opt(name: &'static str, kind: Kind, default: &'static str) -> Param {
    Param {
        name,
        kind,
        default: Some(default),
    }
}

const fn read(id: &'static str, script: &'static str) -> Recipe {
    Recipe {
        id,
        risk: Risk::Read,
        sudo: false,
        stream: false,
        drops_connection: false,
        timeout_s: 30,
        params: &[],
        script,
        mcp: None,
    }
}

const UNIT: Kind = Kind::Name;
const SERVICE_ACTIONS: Kind = Kind::Choice {
    options: &["start", "stop", "restart", "enable", "disable"],
};

pub static RECIPES: &[Recipe] = &[
    // Checks that sudo works (with the given password); changes nothing.
    Recipe {
        sudo: true,
        timeout_s: 15,
        ..read("sudo.check", "echo '{\"ok\":true}'")
    },
    // ---------- Services, logs, processes ----------
    Recipe {
        mcp: Some((
            "services_list",
            "List systemd services on the board: state, sub-state, enabled/disabled, description.",
        )),
        ..read(
            "services.list",
            r#"python3 - <<'PY'
import json, subprocess
def j(*a):
    r = subprocess.run(["systemctl", *a, "--output=json", "--no-pager"], capture_output=True, text=True)
    try:
        return json.loads(r.stdout or "[]")
    except Exception:
        return []
units = j("list-units", "--type=service", "--all")
files = {x["unit_file"]: x["state"] for x in j("list-unit-files", "--type=service")}
out, seen = [], set()
for x in units:
    out.append({"unit": x["unit"], "active": x["active"], "sub": x["sub"],
                "description": x.get("description", ""), "enabled": files.get(x["unit"], "")})
    seen.add(x["unit"])
for name, state in files.items():
    if name not in seen and "@." not in name:
        out.append({"unit": name, "active": "inactive", "sub": "dead", "description": "", "enabled": state})
out.sort(key=lambda x: x["unit"])
print(json.dumps(out))
PY"#,
        )
    },
    Recipe {
        id: "service.action",
        risk: Risk::Change,
        sudo: true,
        params: &[p("unit", UNIT), p("action", SERVICE_ACTIONS)],
        mcp: Some((
            "service_action",
            "Start, stop, restart, enable or disable a systemd service (runs as root; the user confirms).",
        )),
        ..read(
            "service.action",
            "systemctl {{action}} {{unit}} && systemctl is-active {{unit}} || true",
        )
    },
    Recipe {
        stream: true,
        timeout_s: 86_400,
        params: &[
            opt("unit", UNIT, ""),
            opt("lines", Kind::Int { min: 0, max: 5000 }, "200"),
        ],
        ..read(
            "journal.follow",
            r#"u={{unit}}; if [ -n "$u" ]; then exec journalctl -f -n {{lines}} -o short-iso --no-pager -u "$u"; else exec journalctl -f -n {{lines}} -o short-iso --no-pager; fi"#,
        )
    },
    Recipe {
        params: &[
            opt("unit", UNIT, ""),
            opt("lines", Kind::Int { min: 1, max: 2000 }, "100"),
        ],
        mcp: Some((
            "logs_tail",
            "Last lines of the system journal, of one systemd unit when `unit` is given.",
        )),
        ..read(
            "journal.tail",
            r#"u={{unit}}; if [ -n "$u" ]; then journalctl -n {{lines}} -o short-iso --no-pager -u "$u"; else journalctl -n {{lines}} -o short-iso --no-pager; fi"#,
        )
    },
    Recipe {
        mcp: Some((
            "processes_list",
            "Top processes by CPU: pid, user, CPU %, memory %, run time, command.",
        )),
        ..read(
            "processes.list",
            r#"ps -eo pid=,user=,pcpu=,pmem=,etimes=,comm=,args= --sort=-pcpu | head -n 80 | python3 -c '
import json, sys
out = []
for line in sys.stdin:
    f = line.split(None, 6)
    if len(f) < 6:
        continue
    out.append({"pid": int(f[0]), "user": f[1], "cpu": float(f[2]), "mem": float(f[3]),
                "seconds": int(f[4]), "name": f[5], "args": f[6].strip() if len(f) > 6 else f[5]})
print(json.dumps(out))'"#,
        )
    },
    Recipe {
        id: "process.kill",
        risk: Risk::Change,
        sudo: true,
        params: &[
            p(
                "pid",
                Kind::Int {
                    min: 2,
                    max: 4_194_304,
                },
            ),
            opt(
                "signal",
                Kind::Choice {
                    options: &["TERM", "KILL", "INT", "HUP"],
                },
                "TERM",
            ),
        ],
        ..read("process.kill", "kill -s {{signal}} {{pid}}")
    },
    // ---------- Ports and web panels ----------
    Recipe {
        mcp: Some((
            "ports_list",
            "TCP ports the board listens on, with the program and a known web panel name when there is one.",
        )),
        ..read(
            "ports.list",
            r#"(sudo -n ss -ltnpH 2>/dev/null || ss -ltnpH) | python3 -c '
import json, re, sys
known = {22: "SSH", 80: "HTTP", 443: "HTTPS", 1880: "Node-RED", 3000: "Grafana", 5900: "VNC",
         8080: "HTTP", 8086: "InfluxDB", 8123: "Home Assistant", 8888: "Jupyter", 9000: "Portainer",
         9090: "Cockpit", 9443: "Portainer", 1883: "MQTT", 3389: "RDP", 631: "CUPS", 5000: "HTTP",
         8000: "HTTP", 19999: "Netdata", 8443: "HTTPS", 4200: "Web", 5173: "Vite", 3001: "Uptime Kuma"}
web = {80, 443, 1880, 3000, 8080, 8086, 8123, 8888, 9000, 9090, 9443, 5000, 8000, 19999, 8443, 4200, 5173, 3001}
seen = {}
for line in sys.stdin:
    f = line.split()
    if len(f) < 4:
        continue
    addr = f[3]
    host, _, port = addr.rpartition(":")
    try:
        port = int(port)
    except ValueError:
        continue
    m = re.search(r"\(\(\"([^\"]+)\",pid=(\d+)", line)
    e = seen.setdefault(port, {"port": port, "addresses": [], "program": None, "pid": None,
                                "name": known.get(port), "web": port in web})
    h = host.strip("[]")
    if h not in e["addresses"]:
        e["addresses"].append(h)
    if m:
        e["program"], e["pid"] = m.group(1), int(m.group(2))
for e in seen.values():
    e["local"] = all(a in ("127.0.0.1", "::1") or a.startswith("127.") for a in e["addresses"])
print(json.dumps(sorted(seen.values(), key=lambda e: e["port"])))'"#,
        )
    },
    // ---------- Camera ----------
    Recipe {
        ..read(
            "camera.list",
            r#"if ! command -v rpicam-hello >/dev/null; then echo '{"tool":false,"cameras":[]}'; exit 0; fi
rpicam-hello --list-cameras 2>&1 | python3 -c '
import json, re, sys
cams = []
for line in sys.stdin:
    m = re.match(r"\s*(\d+)\s*:\s*(\S+)\s*\[(\d+)x(\d+)", line)
    if m:
        cams.append({"index": int(m.group(1)), "sensor": m.group(2), "width": int(m.group(3)), "height": int(m.group(4))})
print(json.dumps({"tool": True, "cameras": cams}))'"#,
        )
    },
    Recipe {
        params: &[
            opt("camera", Kind::Int { min: 0, max: 7 }, "0"),
            opt(
                "width",
                Kind::Int {
                    min: 160,
                    max: 4608,
                },
                "1280",
            ),
            opt(
                "height",
                Kind::Int {
                    min: 120,
                    max: 3456,
                },
                "720",
            ),
        ],
        mcp: Some((
            "camera_snapshot",
            "Take a JPEG photo with the board's camera (base64 in `jpeg`).",
        )),
        ..read(
            "camera.snapshot",
            r#"command -v rpicam-still >/dev/null || { echo 'rpicam-still is not installed' >&2; exit 4; }
t=$(mktemp --suffix=.jpg)
rpicam-still -n --camera {{camera}} -t 300 --width {{width}} --height {{height}} -e jpg -o "$t" >/dev/null 2>"$t.err" || { (grep -m1 -i 'error' "$t.err" || tail -n1 "$t.err") | sed 's/^ERROR: *//; s/\*//g' >&2; rm -f "$t" "$t.err"; exit 3; }
printf '{"jpeg":"'; base64 -w0 "$t"; printf '"}\n'; rm -f "$t" "$t.err""#,
        )
    },
    Recipe {
        stream: true,
        timeout_s: 86_400,
        params: &[
            opt("camera", Kind::Int { min: 0, max: 7 }, "0"),
            opt(
                "width",
                Kind::Int {
                    min: 160,
                    max: 1920,
                },
                "640",
            ),
            opt(
                "height",
                Kind::Int {
                    min: 120,
                    max: 1080,
                },
                "480",
            ),
            opt("fps", Kind::Int { min: 1, max: 30 }, "10"),
            opt(
                "detect",
                Kind::Choice {
                    options: &[
                        "none",
                        "hailo-yolov8",
                        "hailo-yolov6",
                        "hailo-pose",
                        "imx500-ssd",
                        "imx500-posenet",
                    ],
                },
                "none",
            ),
        ],
        ..read(
            "camera.mjpeg",
            r#"a=/usr/share/rpi-camera-assets; pp=""
case {{detect}} in
  hailo-yolov8) f=hailo_yolov8_inference.json;;
  hailo-yolov6) f=hailo_yolov6_inference.json;;
  hailo-pose) f=hailo_yolov8_pose.json;;
  imx500-ssd) f=imx500_mobilenet_ssd.json;;
  imx500-posenet) f=imx500_posenet.json;;
  *) f="";;
esac
if [ -n "$f" ]; then
  [ -f "$a/$f" ] || { echo "no $a/$f: install hailo-all or imx500-all" >&2; exit 5; }
  pp="--post-process-file $a/$f"
fi
exec rpicam-vid -n --camera {{camera}} -t 0 --codec mjpeg --width {{width}} --height {{height}} --framerate {{fps}} $pp -o - 2>/dev/null"#,
        )
    },
    // ---------- Power and OS updates ----------
    Recipe {
        id: "power.reboot",
        risk: Risk::Danger,
        sudo: true,
        drops_connection: true,
        mcp: Some((
            "reboot",
            "Reboot the board (the user confirms; the board is back in about a minute).",
        )),
        ..read(
            "power.reboot",
            "nohup sh -c 'sleep 1; systemctl reboot' >/dev/null 2>&1 & echo '{\"ok\":true}'",
        )
    },
    Recipe {
        id: "power.shutdown",
        risk: Risk::Danger,
        sudo: true,
        drops_connection: true,
        ..read(
            "power.shutdown",
            "nohup sh -c 'sleep 1; systemctl poweroff' >/dev/null 2>&1 & echo '{\"ok\":true}'",
        )
    },
    Recipe {
        mcp: Some((
            "apt_status",
            "Packages that can be upgraded on the board (security updates marked) and when the package lists were refreshed.",
        )),
        ..read(
            "apt.status",
            r#"apt list --upgradable 2>/dev/null | python3 -c '
import json, os, sys, time
pk = []
for line in sys.stdin:
    if "/" not in line or line.startswith("Listing"):
        continue
    name, rest = line.split("/", 1)
    f = rest.split()
    pk.append({"name": name, "source": f[0] if f else "", "version": f[1] if len(f) > 1 else "",
               "security": "security" in (f[0] if f else "")})
try:
    age = int(time.time() - max(os.path.getmtime(os.path.join("/var/lib/apt/lists", n)) for n in os.listdir("/var/lib/apt/lists") if n.endswith("Release")))
except Exception:
    age = None
reboot = os.path.exists("/var/run/reboot-required")
print(json.dumps({"packages": pk, "security": sum(p["security"] for p in pk), "listsAgeS": age, "rebootRequired": reboot}))'"#,
        )
    },
    Recipe {
        id: "apt.refresh",
        risk: Risk::Change,
        sudo: true,
        stream: true,
        timeout_s: 900,
        ..read("apt.refresh", "exec apt-get update 2>&1")
    },
    Recipe {
        id: "apt.upgrade",
        risk: Risk::Danger,
        sudo: true,
        stream: true,
        timeout_s: 7200,
        ..read(
            "apt.upgrade",
            "export DEBIAN_FRONTEND=noninteractive; exec apt-get -y -o Dpkg::Options::=--force-confold -o Dpkg::Options::=--force-confdef full-upgrade 2>&1",
        )
    },
    // ---------- Backups ----------
    Recipe {
        params: &[p("dir", Kind::Path)],
        ..read(
            "backup.size",
            r#"d={{dir}}; case "$d" in "~"*) d="$HOME${d#\~}";; esac
[ -d "$d" ] || { echo "no such folder: $d" >&2; exit 2; }
printf '{"dir":"%s","bytes":%s}\n' "$d" "$(du -sb -- "$d" 2>/dev/null | cut -f1)""#,
        )
    },
    Recipe {
        stream: true,
        timeout_s: 86_400,
        params: &[p("dir", Kind::Path)],
        ..read(
            "backup.folder",
            r#"d={{dir}}; case "$d" in "~"*) d="$HOME${d#\~}";; esac
exec tar -czf - --warning=no-file-changed -C "$d" ."#,
        )
    },
    Recipe {
        sudo: true,
        ..read(
            "backup.card_info",
            r#"src=$(findmnt -no SOURCE /); disk=/dev/$(lsblk -no pkname "$src" | head -n1)
printf '{"device":"%s","bytes":%s,"model":"%s"}\n' "$disk" "$(blockdev --getsize64 "$disk")" "$(lsblk -dno MODEL "$disk" | tr -d '"')""#,
        )
    },
    Recipe {
        risk: Risk::Change,
        sudo: true,
        stream: true,
        timeout_s: 86_400,
        ..read(
            "backup.card",
            r#"src=$(findmnt -no SOURCE /); disk=/dev/$(lsblk -no pkname "$src" | head -n1)
sync; exec sh -c "dd if=$disk bs=4M status=none | gzip -1""#,
        )
    },
    Recipe {
        risk: Risk::Change,
        timeout_s: 3600,
        params: &[p("archive", Kind::Path), p("dir", Kind::Path)],
        ..read(
            "backup.restore",
            r#"d={{dir}}; case "$d" in "~"*) d="$HOME${d#\~}";; esac
mkdir -p -- "$d" && tar -xzf {{archive}} -C "$d" && rm -f {{archive}} && echo '{"ok":true}'"#,
        )
    },
    // ---------- HAT and sensors ----------
    Recipe {
        mcp: Some((
            "hat_info",
            "The HAT (add-on board) on the GPIO header, read from its ID EEPROM: product, vendor, version. Also lists device-tree overlays from config.txt.",
        )),
        ..read(
            "hat.info",
            r##"python3 - <<'PY'
import json, os, re
d = "/proc/device-tree/hat"
def rd(n):
    try:
        return open(os.path.join(d, n), "rb").read().rstrip(b"\0").decode(errors="replace")
    except OSError:
        return None
hat = {k: rd(k) for k in ("product", "vendor", "uuid", "product_id", "product_ver")} if os.path.isdir(d) else None
overlays = []
for f in ("/boot/firmware/config.txt", "/boot/config.txt"):
    if os.path.exists(f):
        for line in open(f, errors="replace"):
            m = re.match(r"\s*dtoverlay\s*=\s*([^\s#]+)", line)
            if m:
                overlays.append(m.group(1))
        break
print(json.dumps({"present": hat is not None, "hat": hat, "overlays": overlays}))
PY"##,
        )
    },
    Recipe {
        params: &[opt(
            "active",
            Kind::Choice {
                options: &["no", "yes"],
            },
            "no",
        )],
        mcp: Some((
            "sensors_read",
            "Read sensors on the board: 1-Wire DS18B20 thermometers, kernel hwmon/iio sensors, and BME280/BMP280 on I2C bus 1. With active=yes it also sends measurement commands to SHT3x (0x44/0x45) and BH1750 (0x23/0x5C).",
        )),
        ..read(
            "sensors.read",
            r##"ACTIVE={{active}} python3 - <<'PY'
import fcntl, glob, json, os, struct, time
out = {"onewire": [], "hwmon": [], "i2c": [], "i2c_bus": None}
for dev in sorted(glob.glob("/sys/bus/w1/devices/28-*")):
    try:
        raw = open(dev + "/w1_slave").read()
        ok = "YES" in raw.splitlines()[0]
        t = int(raw.split("t=")[-1]) / 1000.0
        out["onewire"].append({"id": os.path.basename(dev), "temp_c": t if ok else None})
    except Exception as e:
        out["onewire"].append({"id": os.path.basename(dev), "error": str(e)})
for hw in sorted(glob.glob("/sys/class/hwmon/hwmon*")):
    try:
        name = open(hw + "/name").read().strip()
    except OSError:
        continue
    vals = {}
    for f in sorted(glob.glob(hw + "/*_input")):
        k = os.path.basename(f)[:-6]
        try:
            v = int(open(f).read())
        except Exception:
            continue
        vals[k] = v / 1000.0 if k.startswith(("temp", "in", "curr")) else v / 1e6 if k.startswith("power") else v
    if vals:
        out["hwmon"].append({"name": name, "values": vals})
I2C_SLAVE = 0x0703
def dev(addr):
    fd = os.open("/dev/i2c-1", os.O_RDWR)
    fcntl.ioctl(fd, I2C_SLAVE, addr)
    return fd
def regs(fd, reg, n):
    os.write(fd, bytes([reg]))
    return os.read(fd, n)
def bme(addr):
    fd = dev(addr)
    try:
        cid = regs(fd, 0xD0, 1)[0]
        if cid not in (0x58, 0x60):
            return None
        c = regs(fd, 0x88, 24)
        T1, T2, T3, P1, P2, P3, P4, P5, P6, P7, P8, P9 = struct.unpack("<HhhHhhhhhhhh", c)
        hum = cid == 0x60
        if hum:
            H1 = regs(fd, 0xA1, 1)[0]
            e = regs(fd, 0xE1, 7)
            H2 = struct.unpack("<h", e[0:2])[0]; H3 = e[2]
            H4 = (e[3] << 4) | (e[4] & 0x0F); H5 = (e[5] << 4) | (e[4] >> 4)
            H4 = H4 - 4096 if H4 > 2047 else H4; H5 = H5 - 4096 if H5 > 2047 else H5
            H6 = struct.unpack("<b", e[6:7])[0]
            os.write(fd, bytes([0xF2, 0x01]))
        os.write(fd, bytes([0xF4, 0x25]))  # forced mode, x1 oversampling
        time.sleep(0.05)
        d = regs(fd, 0xF7, 8)
        adc_p = (d[0] << 12) | (d[1] << 4) | (d[2] >> 4)
        adc_t = (d[3] << 12) | (d[4] << 4) | (d[5] >> 4)
        v1 = (adc_t / 16384.0 - T1 / 1024.0) * T2
        v2 = ((adc_t / 131072.0 - T1 / 8192.0) ** 2) * T3
        tf = v1 + v2; t = tf / 5120.0
        v1 = tf / 2.0 - 64000.0; v2 = v1 * v1 * P6 / 32768.0 + v1 * P5 * 2.0
        v2 = v2 / 4.0 + P4 * 65536.0; v1 = (P3 * v1 * v1 / 524288.0 + P2 * v1) / 524288.0
        v1 = (1.0 + v1 / 32768.0) * P1
        p = None
        if v1:
            p = 1048576.0 - adc_p; p = (p - v2 / 4096.0) * 6250.0 / v1
            v1 = P9 * p * p / 2147483648.0; v2 = p * P8 / 32768.0
            p = (p + (v1 + v2 + P7) / 16.0) / 100.0
        r = {"addr": addr, "chip": "BME280" if hum else "BMP280", "temp_c": round(t, 2), "pressure_hpa": round(p, 1) if p else None}
        if hum:
            adc_h = (d[6] << 8) | d[7]
            h = tf - 76800.0
            h = (adc_h - (H4 * 64.0 + H5 / 16384.0 * h)) * (H2 / 65536.0 * (1.0 + H6 / 67108864.0 * h * (1.0 + H3 / 67108864.0 * h)))
            h = h * (1.0 - H1 * h / 524288.0)
            r["humidity_pct"] = round(max(0.0, min(100.0, h)), 1)
        return r
    finally:
        os.close(fd)
def sht(addr):
    fd = dev(addr)
    try:
        os.write(fd, bytes([0x24, 0x00])); time.sleep(0.02)
        d = os.read(fd, 6)
        t = -45 + 175 * ((d[0] << 8) | d[1]) / 65535.0
        h = 100 * ((d[3] << 8) | d[4]) / 65535.0
        return {"addr": addr, "chip": "SHT3x", "temp_c": round(t, 2), "humidity_pct": round(h, 1)}
    finally:
        os.close(fd)
def bh(addr):
    fd = dev(addr)
    try:
        os.write(fd, bytes([0x20])); time.sleep(0.18)
        d = os.read(fd, 2)
        return {"addr": addr, "chip": "BH1750", "lux": round(((d[0] << 8) | d[1]) / 1.2, 1)}
    finally:
        os.close(fd)
if os.path.exists("/dev/i2c-1"):
    out["i2c_bus"] = 1
    probes = [(0x76, bme), (0x77, bme)]
    if os.environ.get("ACTIVE") == "yes":
        probes += [(0x44, sht), (0x45, sht), (0x23, bh), (0x5C, bh)]
    for addr, fn in probes:
        try:
            r = fn(addr)
            if r:
                out["i2c"].append(r)
        except OSError:
            pass
print(json.dumps(out))
PY"##,
        )
    },
    // ---------- Security audit ----------
    Recipe {
        timeout_s: 60,
        mcp: Some((
            "security_audit",
            "Check the board's security: SSH password and root logins, whether this user's password is still a well-known default, pending security updates, automatic updates, firewall, services listening on the network. Reads only.",
        )),
        ..read(
            "security.audit",
            r##"python3 - <<'PY'
import glob, json, os, re, shutil, subprocess
def run(c):
    try:
        return subprocess.run(c, shell=True, capture_output=True, text=True, timeout=30).stdout
    except Exception:
        return ""
checks = []
def add(id, status, **kw):
    checks.append(dict(id=id, status=status, **kw))
conf = {}
for f in ["/etc/ssh/sshd_config"] + sorted(glob.glob("/etc/ssh/sshd_config.d/*.conf")):
    try:
        for line in open(f, errors="replace"):
            m = re.match(r"\s*(\w+)\s+(\S+)", line)
            if m and not line.lstrip().startswith("#"):
                conf.setdefault(m.group(1).lower(), m.group(2).lower())
    except OSError:
        pass
eff = run("sudo -n sshd -T 2>/dev/null")
for line in eff.splitlines():
    k, _, v = line.partition(" ")
    if k in ("passwordauthentication", "permitrootlogin", "kbdinteractiveauthentication"):
        conf[k] = v.lower()
pw = conf.get("passwordauthentication", "yes")
keys = os.path.exists(os.path.expanduser("~/.ssh/authorized_keys")) and os.path.getsize(os.path.expanduser("~/.ssh/authorized_keys")) > 0
add("ssh_password", "warn" if pw == "yes" else "ok", value=pw, keys=keys, fix="ssh.password_off" if pw == "yes" and keys else None)
root = conf.get("permitrootlogin", "prohibit-password")
add("ssh_root", "bad" if root == "yes" else "ok", value=root, fix="ssh.root_off" if root == "yes" else None)
# Default passwords: compare this user's hash with well-known ones, only when /etc/shadow is readable via sudo -n.
shadow = run("sudo -n getent shadow \"$(id -un)\" 2>/dev/null").strip()
if shadow:
    h = shadow.split(":")[1]
    weak = False
    if h.startswith("$"):
        import ctypes, ctypes.util
        lib = ctypes.CDLL(ctypes.util.find_library("crypt") or "libcrypt.so.1")
        lib.crypt.restype = ctypes.c_char_p
        lib.crypt.argtypes = [ctypes.c_char_p, ctypes.c_char_p]
        for guess in ("raspberry", "password", "pi", "123456", "admin", os.environ.get("USER", "")):
            try:
                r = lib.crypt(guess.encode(), h.encode())
                if guess and r and r.decode() == h:
                    weak = True
            except Exception:
                pass
    add("default_password", "bad" if weak else "ok")
else:
    add("default_password", "unknown")
up = run("apt list --upgradable 2>/dev/null")
sec = len([l for l in up.splitlines() if "-security" in l])
total = len([l for l in up.splitlines() if "/" in l])
add("updates", "bad" if sec else ("warn" if total > 20 else "ok"), security=sec, total=total)
ua = os.path.exists("/usr/bin/unattended-upgrade")
add("auto_updates", "ok" if ua else "warn", fix=None if ua else "security.auto_updates")
fw = "none"
if shutil.which("ufw"):
    fw = "ufw:" + (run("sudo -n ufw status 2>/dev/null").splitlines() or ["unknown"])[0].split(":")[-1].strip()
elif run("sudo -n nft list ruleset 2>/dev/null").strip():
    fw = "nftables"
add("firewall", "ok" if fw not in ("none", "ufw:inactive") else "warn", value=fw)
ports = []
for line in run("ss -H -ltnu 2>/dev/null").splitlines():
    f = line.split()
    if len(f) < 5:
        continue
    addr = f[4]
    host, _, port = addr.rpartition(":")
    if host.strip("[]") in ("127.0.0.1", "::1") or host.startswith("127.") or "%lo" in host:
        continue
    ports.append(f[0] + "/" + port)
ports = sorted(set(ports))
add("listening", "ok" if len(ports) <= 2 else "warn", ports=ports)
print(json.dumps({"checks": checks, "sudo": bool(eff)}))
PY"##,
        )
    },
    Recipe {
        risk: Risk::Danger,
        sudo: true,
        ..read(
            "ssh.password_off",
            r##"[ -s "$HOME/.ssh/authorized_keys" ] || { echo "no authorized key for this user: refusing" >&2; exit 3; }
printf '# Added by BoardIt: log in with keys only. Delete this file to undo.\nPasswordAuthentication no\nKbdInteractiveAuthentication no\n' > /etc/ssh/sshd_config.d/05-boardit-keys-only.conf
sshd -t || { rm -f /etc/ssh/sshd_config.d/05-boardit-keys-only.conf; exit 4; }
systemctl reload ssh 2>/dev/null || systemctl reload sshd
echo '{"ok":true,"undo":"ssh.password_on"}'"##,
        )
    },
    Recipe {
        risk: Risk::Change,
        sudo: true,
        ..read(
            "ssh.password_on",
            r##"rm -f /etc/ssh/sshd_config.d/05-boardit-keys-only.conf
systemctl reload ssh 2>/dev/null || systemctl reload sshd
echo '{"ok":true}'"##,
        )
    },
    Recipe {
        risk: Risk::Danger,
        sudo: true,
        ..read(
            "ssh.root_off",
            r##"printf '# Added by BoardIt. Delete this file to undo.\nPermitRootLogin no\n' > /etc/ssh/sshd_config.d/05-boardit-no-root.conf
sshd -t || { rm -f /etc/ssh/sshd_config.d/05-boardit-no-root.conf; exit 4; }
systemctl reload ssh 2>/dev/null || systemctl reload sshd
echo '{"ok":true}'"##,
        )
    },
    Recipe {
        risk: Risk::Change,
        sudo: true,
        stream: true,
        timeout_s: 1800,
        ..read(
            "security.auto_updates",
            r##"export DEBIAN_FRONTEND=noninteractive
apt-get install -y unattended-upgrades 2>&1 && echo 'BoardIt: automatic security updates are on.'"##,
        )
    },
    // ---------- Board settings ----------
    Recipe {
        sudo: true,
        mcp: Some((
            "board_config",
            "Which interfaces are on (SSH, I2C, SPI, serial port, 1-Wire, VNC), the bootloader version and boot order, and where config.txt is. Reads only.",
        )),
        ..read(
            "config.interfaces",
            r##"g() { v=$(raspi-config nonint "get_$1" 2>/dev/null); case "$v" in 0) echo true;; 1) echo false;; *) echo null;; esac; }
cfg=/boot/firmware/config.txt; [ -f "$cfg" ] || cfg=/boot/config.txt
eep=$(rpi-eeprom-update 2>/dev/null | tr -d '\r')
order=$(rpi-eeprom-config 2>/dev/null | sed -n 's/^BOOT_ORDER=//p' | head -n1)
upd=false; echo "$eep" | grep -q 'UPDATE AVAILABLE' && upd=true
cur=$(echo "$eep" | sed -n 's/.*CURRENT: //p' | head -n1 | sed 's/"//g')
printf '{"ssh":%s,"i2c":%s,"spi":%s,"serial":%s,"onewire":%s,"vnc":%s,"config":"%s","bootOrder":"%s","eepromUpdate":%s,"eepromCurrent":"%s"}\n' \
  "$(g ssh)" "$(g i2c)" "$(g spi)" "$(g serial_hw)" "$(g onewire)" "$(g vnc)" "$cfg" "$order" "$upd" "$cur""##,
        )
    },
    Recipe {
        risk: Risk::Change,
        sudo: true,
        timeout_s: 120,
        params: &[
            p(
                "iface",
                Kind::Choice {
                    options: &["ssh", "i2c", "spi", "serial_hw", "onewire", "vnc"],
                },
            ),
            p(
                "on",
                Kind::Choice {
                    options: &["yes", "no"],
                },
            ),
        ],
        ..read(
            "config.interface_set",
            r##"i={{iface}}; on={{on}}
if [ "$i" = ssh ] && [ "$on" = no ] && [ -n "$SSH_CONNECTION" ]; then echo "refusing: this would cut the SSH connection BoardIt uses" >&2; exit 3; fi
v=1; [ "$on" = yes ] && v=0
raspi-config nonint "do_$i" "$v" >/dev/null 2>&1 || raspi-config nonint "do_$i" "$v"
reboot=false; case "$i" in serial_hw|onewire|spi|i2c) reboot=true;; esac
printf '{"ok":true,"reboot":%s}\n' "$reboot""##,
        )
    },
    read(
        "config.txt_read",
        r##"cfg=/boot/firmware/config.txt; [ -f "$cfg" ] || cfg=/boot/config.txt
python3 -c 'import json,sys,glob,os; p=sys.argv[1]; print(json.dumps({"path":p,"text":open(p,errors="replace").read(),"backups":sorted((os.path.basename(b) for b in glob.glob(p+".boardit-*")),reverse=True)[:10]}))' "$cfg""##,
    ),
    Recipe {
        risk: Risk::Danger,
        sudo: true,
        params: &[p("text", Kind::Text { max: 65536 })],
        ..read(
            "config.txt_write",
            r##"cfg=/boot/firmware/config.txt; [ -f "$cfg" ] || cfg=/boot/config.txt
b="$cfg.boardit-$(date +%Y%m%d-%H%M%S)"
cp -p "$cfg" "$b" || exit 4
printf '%s' {{text}} > "$cfg.boardit-new" && mv "$cfg.boardit-new" "$cfg" && sync
printf '{"ok":true,"backup":"%s"}\n' "$(basename "$b")""##,
        )
    },
    Recipe {
        risk: Risk::Change,
        sudo: true,
        params: &[p("name", Kind::Name)],
        ..read(
            "config.txt_restore",
            r##"cfg=/boot/firmware/config.txt; [ -f "$cfg" ] || cfg=/boot/config.txt
b="$(dirname "$cfg")/"{{name}}
case "$(basename "$b")" in config.txt.boardit-*) ;; *) echo "not a BoardIt backup" >&2; exit 2;; esac
[ -f "$b" ] || { echo "no such backup" >&2; exit 2; }
cp -p "$cfg" "$cfg.boardit-$(date +%Y%m%d-%H%M%S)" && cp -p "$b" "$cfg" && sync && echo '{"ok":true}'"##,
        )
    },
    Recipe {
        risk: Risk::Danger,
        sudo: true,
        params: &[p(
            "order",
            Kind::Choice {
                options: &["B1", "B2", "B3"],
            },
        )],
        ..read(
            "eeprom.boot_order",
            r##"raspi-config nonint do_boot_order {{order}} && echo '{"ok":true,"reboot":true}'"##,
        )
    },
    Recipe {
        risk: Risk::Danger,
        sudo: true,
        stream: true,
        timeout_s: 600,
        ..read("eeprom.update", r##"rpi-eeprom-update -a 2>&1"##)
    },
    // ---------- Wi-Fi ----------
    Recipe {
        timeout_s: 40,
        params: &[opt(
            "rescan",
            Kind::Choice {
                options: &["no", "yes"],
            },
            "no",
        )],
        mcp: Some((
            "wifi_list",
            "Wi-Fi networks the board sees (name, signal, security), its saved connections with priority, and which connection carries the SSH link of BoardIt.",
        )),
        ..read(
            "wifi.list",
            r##"RESCAN={{rescan}} python3 - <<'PY'
import json, os, subprocess
def nm(*a):
    return subprocess.run(["nmcli", "-t", "-e", "yes", *a], capture_output=True, text=True, timeout=30).stdout
def split(line):
    out, cur, esc = [], "", False
    for ch in line:
        if esc: cur += ch; esc = False
        elif ch == "\\": esc = True
        elif ch == ":": out.append(cur); cur = ""
        else: cur += ch
    out.append(cur)
    return out
seen = {}
for l in nm("-f", "IN-USE,SSID,SIGNAL,SECURITY,CHAN", "dev", "wifi", "list", "--rescan", "yes" if os.environ.get("RESCAN") == "yes" else "auto").splitlines():
    u, ssid, sig, sec, ch = (split(l) + [""] * 5)[:5]
    if not ssid: continue
    s = int(sig or 0)
    if ssid not in seen or s > seen[ssid]["signal"]:
        seen[ssid] = {"ssid": ssid, "signal": s, "security": sec, "channel": ch, "inUse": u == "*"}
saved = []
for l in nm("-f", "NAME,TYPE,AUTOCONNECT-PRIORITY,DEVICE", "con", "show").splitlines():
    n, t, pr, dev = (split(l) + [""] * 4)[:4]
    if t == "802-11-wireless":
        saved.append({"name": n, "priority": int(pr or 0), "active": bool(dev), "device": dev})
via = None
ip = (os.environ.get("SSH_CONNECTION") or "").split(" ")[2:3]
if ip:
    for l in subprocess.run(["ip", "-o", "-4", "addr"], capture_output=True, text=True).stdout.splitlines():
        f = l.split()
        if len(f) > 3 and f[3].split("/")[0] == ip[0]:
            via = f[1]
link = None
if via:
    for l in nm("-f", "NAME,DEVICE", "con", "show", "--active").splitlines():
        n, dev = (split(l) + [""])[:2]
        if dev == via: link = n
print(json.dumps({"networks": sorted(seen.values(), key=lambda x: -x["signal"]), "saved": saved, "sshDevice": via, "sshConnection": link}))
PY"##,
        )
    },
    Recipe {
        risk: Risk::Change,
        sudo: true,
        timeout_s: 60,
        params: &[
            p("ssid", Kind::Text { max: 64 }),
            opt("psk", Kind::Text { max: 128 }, ""),
        ],
        ..read(
            "wifi.add",
            r##"ssid={{ssid}}; psk={{psk}}
if [ -n "$psk" ]; then
  nmcli con add type wifi con-name "$ssid" ssid "$ssid" wifi-sec.key-mgmt wpa-psk wifi-sec.psk "$psk" connection.autoconnect yes >/dev/null
else
  nmcli con add type wifi con-name "$ssid" ssid "$ssid" connection.autoconnect yes >/dev/null
fi && echo '{"ok":true}'"##,
        )
    },
    Recipe {
        risk: Risk::Change,
        sudo: true,
        params: &[p("name", Kind::Text { max: 128 })],
        ..read(
            "wifi.forget",
            r##"n={{name}}
via=$(ip -o -4 addr | awk -v ip="$(echo "$SSH_CONNECTION" | cut -d' ' -f3)" '{split($4,a,"/"); if (a[1]==ip) print $2}')
if [ -n "$via" ] && nmcli -t -f NAME,DEVICE con show --active | grep -qxF "$n:$via"; then echo "refusing: BoardIt is connected through this network" >&2; exit 3; fi
nmcli con delete "$n" >/dev/null && echo '{"ok":true}'"##,
        )
    },
    Recipe {
        risk: Risk::Change,
        sudo: true,
        params: &[
            p("name", Kind::Text { max: 128 }),
            p(
                "priority",
                Kind::Int {
                    min: -999,
                    max: 999,
                },
            ),
        ],
        ..read(
            "wifi.priority",
            r##"nmcli con modify {{name}} connection.autoconnect-priority {{priority}} && echo '{"ok":true}'"##,
        )
    },
    // ---------- Power and stress ----------
    Recipe {
        mcp: Some((
            "power_read",
            "Power drawn by a Raspberry Pi 5 right now, in watts, per supply rail (from the PMIC), plus the 5 V input voltage. Other models report no rails.",
        )),
        ..read(
            "power.read",
            r##"vcgencmd pmic_read_adc 2>/dev/null | python3 -c '
import json, re, sys
a, v = {}, {}
for l in sys.stdin:
    m = re.match(r"\s*(\S+)_([AV])\s+\w+\(\d+\)=([\d.]+)", l)
    if m:
        (a if m.group(2) == "A" else v)[m.group(1)] = float(m.group(3))
rails = [{"name": k, "v": round(v[k], 3), "a": round(a[k], 4), "w": round(a[k] * v[k], 3)} for k in a if k in v]
print(json.dumps({"totalW": round(sum(r["w"] for r in rails), 2) if rails else None, "inputV": v.get("EXT5V"), "rails": sorted(rails, key=lambda r: -r["w"])}))'"##,
        )
    },
    Recipe {
        risk: Risk::Change,
        stream: true,
        timeout_s: 700,
        params: &[p("seconds", Kind::Int { min: 10, max: 600 })],
        ..read(
            "stress.run",
            r##"S={{seconds}} python3 - <<'PY'
import json, multiprocessing as mp, os, subprocess, sys, time
def burn(stop):
    x = 0.0001
    while time.time() < stop:
        for _ in range(20000): x = x * 1.0000001 + 0.5
def vc(*a):
    try: return subprocess.run(["vcgencmd", *a], capture_output=True, text=True, timeout=5).stdout.strip()
    except Exception: return ""
def sample(phase, t0):
    temp = vc("measure_temp").replace("temp=", "").replace("'C", "")
    freq = vc("measure_clock", "arm").split("=")[-1]
    thr = vc("get_throttled").split("=")[-1]
    print(json.dumps({"t": round(time.time() - t0, 1), "phase": phase, "temp": float(temp or 0), "mhz": round(int(freq or 0) / 1e6), "throttled": thr}), flush=True)
secs = int(os.environ["S"]); t0 = time.time()
for _ in range(3): sample("idle", t0); time.sleep(1)
stop = time.time() + secs
procs = [mp.Process(target=burn, args=(stop,)) for _ in range(os.cpu_count() or 4)]
for p in procs: p.start()
while time.time() < stop: sample("load", t0); time.sleep(2)
for p in procs: p.join()
for _ in range(5): sample("cool", t0); time.sleep(2)
PY"##,
        )
    },
    // ---------- Storage ----------
    Recipe {
        mcp: Some((
            "storage_health",
            "Drives of the board: SD card details (name, manufacturer, date), NVMe health when smartctl or nvme-cli is installed, I/O errors in the kernel log, and free space.",
        )),
        ..read(
            "storage.health",
            r##"python3 - <<'PY'
import glob, json, os, shutil, subprocess
def rd(p):
    try: return open(p).read().strip()
    except OSError: return None
def run(c):
    try: return subprocess.run(c, shell=True, capture_output=True, text=True, timeout=20).stdout
    except Exception: return ""
MAKERS = {"0x000003": "SanDisk", "0x00001b": "Samsung", "0x000002": "Kingston/Toshiba", "0x000027": "Phison", "0x000028": "Lexar", "0x000074": "Transcend", "0x00009f": "Kingston", "0x0000ad": "Longsys"}
drives = []
for b in sorted(glob.glob("/sys/block/*")):
    n = os.path.basename(b)
    if n.startswith(("loop", "ram", "zram")): continue
    size = int(rd(b + "/size") or 0) * 512
    d = {"name": n, "bytes": size, "removable": rd(b + "/removable") == "1"}
    if n.startswith("mmcblk"):
        dev = b + "/device"
        m = rd(dev + "/manfid")
        d.update(kind=rd(dev + "/type") or "SD", model=rd(dev + "/name"), maker=MAKERS.get(m or "", m), date=rd(dev + "/date"))
        life = rd(dev + "/life_time")
        if life: d["lifeTime"] = life
    elif n.startswith("nvme"):
        d["kind"] = "NVMe"; d["model"] = rd(b + "/device/model")
        js = run(f"sudo -n smartctl -j -a /dev/{n} 2>/dev/null")
        if js.strip():
            try:
                s = json.loads(js); h = s.get("nvme_smart_health_information_log", {})
                d["smart"] = {"passed": s.get("smart_status", {}).get("passed"), "usedPct": h.get("percentage_used"), "temp": h.get("temperature"), "mediaErrors": h.get("media_errors")}
            except Exception: pass
        elif shutil.which("nvme"):
            d["smart"] = {"raw": run(f"sudo -n nvme smart-log /dev/{n} 2>/dev/null")[:1500]}
    else:
        d["kind"] = "USB"; d["model"] = rd(b + "/device/model")
    drives.append(d)
log = run("sudo -n dmesg 2>/dev/null || dmesg 2>/dev/null")
errs = [l for l in log.splitlines() if any(k in l for k in ("I/O error", "mmc0: Timeout", "card stuck", "EXT4-fs error", "Buffer I/O"))]
du = shutil.disk_usage("/")
print(json.dumps({"drives": drives, "ioErrors": len(errs), "lastErrors": errs[-5:], "dmesgReadable": bool(log.strip()), "root": {"total": du.total, "free": du.free}}))
PY"##,
        )
    },
    Recipe {
        risk: Risk::Change,
        timeout_s: 300,
        ..read(
            "storage.speed",
            r##"f=/var/tmp/boardit-speed.$$; trap 'rm -f "$f"' EXIT
w=$(dd if=/dev/zero of="$f" bs=1M count=256 oflag=direct conv=fsync 2>&1 | tail -n1)
r=$(dd if="$f" of=/dev/null bs=1M iflag=direct 2>&1 | tail -n1)
python3 -c 'import json,re,sys
def mbs(s):
    m=re.search(r"([\d.,]+)\s*([kMG]?B)/s", s)
    if not m: return None
    v=float(m.group(1).replace(",", ".")); u=m.group(2)
    return round(v*{"kB":0.001,"MB":1,"GB":1000,"B":1e-6}[u],1)
print(json.dumps({"writeMBs":mbs(sys.argv[1]),"readMBs":mbs(sys.argv[2])}))' "$w" "$r""##,
        )
    },
    // ---------- App catalog and Docker ----------
    Recipe {
        mcp: Some((
            "apps_status",
            "Which catalog apps are installed or running on the board: Docker, Node-RED, Mosquitto, Home Assistant, Pi-hole, Grafana, Portainer, Tailscale, Raspberry Pi Connect.",
        )),
        ..read(
            "apps.status",
            r##"has() { command -v "$1" >/dev/null 2>&1 && echo true || echo false; }
svc() { systemctl is-active "$1" 2>/dev/null | grep -qx active && echo true || echo false; }
D=docker; docker ps >/dev/null 2>&1 || D="sudo -n docker"
ctr() { $D ps -a --format '{{.Names}} {{.State}}' 2>/dev/null | awk -v n="$1" '$1==n{print $2}'; }
c() { s=$(ctr "$1"); [ -n "$s" ] && printf '"%s"' "$s" || echo null; }
printf '{"docker":%s,"dockerRunning":%s,"nodered":%s,"noderedRunning":%s,"mosquitto":%s,"tailscale":%s,"rpiConnect":%s,"homeassistant":%s,"pihole":%s,"grafana":%s,"portainer":%s}\n' \
  "$(has docker)" "$(svc docker)" "$(has node-red)" "$(svc nodered)" "$(svc mosquitto)" "$(has tailscale)" "$(has rpi-connect)" \
  "$(c homeassistant)" "$(c pihole)" "$(c grafana)" "$(c portainer)""##,
        )
    },
    Recipe {
        risk: Risk::Change,
        sudo: true,
        stream: true,
        timeout_s: 3600,
        params: &[p(
            "app",
            Kind::Choice {
                options: &[
                    "docker",
                    "nodered",
                    "mosquitto",
                    "homeassistant",
                    "pihole",
                    "grafana",
                    "portainer",
                    "tailscale",
                    "rpi-connect",
                    "x11vnc",
                    "wayvnc",
                ],
            },
        )],
        ..read(
            "apps.install",
            r##"set -e
export DEBIAN_FRONTEND=noninteractive
U="${SUDO_USER:-$(logname 2>/dev/null || echo pi)}"
need_docker() {
  if ! command -v docker >/dev/null 2>&1; then
    echo '>>> Installing Docker'; apt-get update; apt-get install -y docker.io docker-compose
    systemctl enable --now docker; usermod -aG docker "$U" || true
  fi
}
run_ctr() { name=$1; shift; docker rm -f "$name" >/dev/null 2>&1 || true; echo ">>> Starting $name"; docker run -d --name "$name" --restart unless-stopped "$@"; }
case {{app}} in
  docker) need_docker ;;
  nodered) echo '>>> Installing Node-RED (official script)'; apt-get install -y curl
    su - "$U" -c 'bash <(curl -sL https://github.com/node-red/linux-installers/releases/latest/download/update-nodejs-and-nodered-deb) --confirm-install --confirm-pi --no-init'
    systemctl enable --now nodered ;;
  mosquitto) apt-get update; apt-get install -y mosquitto mosquitto-clients; systemctl enable --now mosquitto ;;
  homeassistant) need_docker; run_ctr homeassistant --privileged --network=host -e TZ="$(cat /etc/timezone 2>/dev/null || echo UTC)" -v /opt/homeassistant:/config -v /run/dbus:/run/dbus:ro ghcr.io/home-assistant/home-assistant:stable ;;
  pihole) need_docker; run_ctr pihole -p 53:53/tcp -p 53:53/udp -p 8081:80 -v /opt/pihole:/etc/pihole -e TZ="$(cat /etc/timezone 2>/dev/null || echo UTC)" pihole/pihole:latest ;;
  grafana) need_docker; run_ctr grafana -p 3000:3000 -v grafana-data:/var/lib/grafana grafana/grafana-oss:latest ;;
  portainer) need_docker; run_ctr portainer -p 9443:9443 -v /var/run/docker.sock:/var/run/docker.sock -v portainer_data:/data portainer/portainer-ce:latest ;;
  tailscale) apt-get install -y curl; curl -fsSL https://tailscale.com/install.sh | sh; echo '>>> Run "sudo tailscale up" in the terminal and open the link it prints to sign in.' ;;
  rpi-connect) apt-get update; apt-get install -y rpi-connect; echo '>>> Sign in: run "rpi-connect signin" in the terminal and open the link.' ;;
  x11vnc) apt-get update; apt-get install -y x11vnc ;;
  wayvnc) apt-get update; apt-get install -y wayvnc ;;
esac
echo '>>> Done'"##,
        )
    },
    Recipe {
        sudo: true,
        mcp: Some((
            "docker_list",
            "Docker containers on the board: name, image, state, status and published ports.",
        )),
        ..read(
            "docker.list",
            r##"command -v docker >/dev/null 2>&1 || { echo '{"installed":false,"containers":[]}'; exit 0; }
docker ps -a --format '{{json .}}' | python3 -c 'import json,sys; c=[json.loads(l) for l in sys.stdin if l.strip()]; print(json.dumps({"installed":True,"containers":[{"id":x["ID"],"name":x["Names"],"image":x["Image"],"state":x["State"],"status":x["Status"],"ports":x["Ports"]} for x in c]}))'"##,
        )
    },
    Recipe {
        risk: Risk::Change,
        sudo: true,
        timeout_s: 120,
        params: &[
            p("name", Kind::Name),
            p(
                "action",
                Kind::Choice {
                    options: &["start", "stop", "restart"],
                },
            ),
        ],
        mcp: Some((
            "docker_action",
            "Start, stop or restart a Docker container on the board. The user confirms it in the BoardIt window.",
        )),
        ..read(
            "docker.action",
            r##"docker {{action}} {{name}} >/dev/null && echo '{"ok":true}'"##,
        )
    },
    Recipe {
        sudo: true,
        stream: true,
        timeout_s: 86_400,
        params: &[p("name", Kind::Name)],
        ..read(
            "docker.logs",
            r##"exec docker logs -f --tail 200 {{name}} 2>&1"##,
        )
    },
    // ---------- Remote access ----------
    read(
        "connect.status",
        r##"command -v rpi-connect >/dev/null 2>&1 || { echo '{"installed":false}'; exit 0; }
s=$(rpi-connect status 2>&1 | tr -d '\r')
python3 -c 'import json,sys; print(json.dumps({"installed":True,"status":sys.argv[1]}))' "$s""##,
    ),
    Recipe {
        risk: Risk::Change,
        params: &[p(
            "action",
            Kind::Choice {
                options: &["on", "off"],
            },
        )],
        ..read(
            "connect.toggle",
            r##"rpi-connect {{action}} >/dev/null 2>&1 && echo '{"ok":true}'"##,
        )
    },
    // ---------- Terminal sessions ----------
    read(
        "term.tmux",
        r##"if command -v tmux >/dev/null 2>&1; then
  s=$(tmux ls -F '#{session_name}' 2>/dev/null | tr '\n' ' ')
  printf '{"installed":true,"sessions":"%s"}\n' "$s"
else echo '{"installed":false,"sessions":""}'; fi"##,
    ),
    Recipe {
        risk: Risk::Change,
        sudo: true,
        stream: true,
        timeout_s: 600,
        ..read(
            "pkg.tmux",
            r##"DEBIAN_FRONTEND=noninteractive apt-get install -y tmux 2>&1"##,
        )
    },
    // ---------- Screen ----------
    read(
        "screen.outputs",
        r##"rt="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
wl=$(cd "$rt" 2>/dev/null && ls | grep -E '^wayland-[0-9]+$' | head -n1)
[ -n "$wl" ] && command -v wlr-randr >/dev/null 2>&1 || { echo '[]'; exit 0; }
WAYLAND_DISPLAY="$wl" XDG_RUNTIME_DIR="$rt" wlr-randr --json | python3 -c '
import json, sys
out = []
for o in json.load(sys.stdin):
    cur = next((m for m in o.get("modes", []) if m.get("current")), None)
    out.append({"name": o["name"], "description": o.get("description") or "", "enabled": o.get("enabled", False),
                "headless": o["name"].startswith(("NOOP", "HEADLESS")),
                "width": cur and cur["width"], "height": cur and cur["height"],
                "modes": sorted({(m["width"], m["height"]) for m in o.get("modes", [])}, reverse=True)[:12]})
print(json.dumps(out))'"##,
    ),
    Recipe {
        risk: Risk::Change,
        params: &[
            p("output", Kind::Name),
            p(
                "size",
                Kind::Choice {
                    options: &["1280x720", "1600x900", "1920x1080", "2560x1440", "1024x768"],
                },
            ),
        ],
        ..read(
            "screen.mode",
            r##"rt="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
wl=$(cd "$rt" && ls | grep -E '^wayland-[0-9]+$' | head -n1)
WAYLAND_DISPLAY="$wl" XDG_RUNTIME_DIR="$rt" wlr-randr --output {{output}} --custom-mode {{size}} && echo '{"ok":true}'"##,
        )
    },
    // ---------- Microcontrollers on the board's USB ----------
    Recipe {
        mcp: Some((
            "mcu_list",
            "USB devices plugged into the board, with serial ports and recognised microcontrollers (Raspberry Pi Pico, Arduino, ESP32, USB-serial chips), plus which flashing tools are installed.",
        )),
        ..read(
            "mcu.list",
            r##"python3 - <<'PY'
import glob, json, os, re, shutil, subprocess
KNOWN = {"2e8a": "Raspberry Pi (Pico / RP2040 / RP2350)", "2341": "Arduino", "2a03": "Arduino", "1a86": "CH340 USB-serial (Arduino clone, ESP32 board)",
         "10c4": "CP210x USB-serial (ESP32 board)", "0403": "FTDI USB-serial", "303a": "Espressif (ESP32-S2/S3/C3)", "239a": "Adafruit"}
KIND = {"2e8a": "pico", "2341": "arduino", "2a03": "arduino", "1a86": "serial", "10c4": "esp32", "0403": "serial", "303a": "esp32", "239a": "pico"}
def rd(p):
    try: return open(p).read().strip()
    except OSError: return ""
devs = []
for d in sorted(glob.glob("/sys/bus/usb/devices/*")):
    vid, pid = rd(d + "/idVendor"), rd(d + "/idProduct")
    if not vid or rd(d + "/bDeviceClass") == "09": continue
    ports = []
    for tty in glob.glob(d + "/*/tty/*") + glob.glob(d + "/*/ttyUSB*"):
        ports.append("/dev/" + os.path.basename(tty))
    devs.append({"vid": vid, "pid": pid, "product": rd(d + "/product"), "manufacturer": rd(d + "/manufacturer"),
                 "known": KNOWN.get(vid), "kind": KIND.get(vid), "ports": sorted(set(ports)),
                 "bootsel": vid == "2e8a" and pid in ("0003", "000f")})
byid = {os.path.realpath(p): p for p in glob.glob("/dev/serial/by-id/*")}
for d in devs:
    d["portIds"] = [byid.get(p, p) for p in d["ports"]]
tools = {t: bool(shutil.which(t)) for t in ("picotool", "avrdude", "arduino-cli", "esptool", "esptool.py")}
print(json.dumps({"devices": devs, "tools": tools}))
PY"##,
        )
    },
    Recipe {
        risk: Risk::Change,
        sudo: true,
        stream: true,
        timeout_s: 900,
        params: &[p(
            "tool",
            Kind::Choice {
                options: &["picotool", "avrdude", "esptool"],
            },
        )],
        ..read(
            "mcu.tools_install",
            r##"export DEBIAN_FRONTEND=noninteractive
apt-get update >/dev/null 2>&1
apt-get install -y {{tool}} 2>&1"##,
        )
    },
    Recipe {
        risk: Risk::Danger,
        stream: true,
        timeout_s: 600,
        params: &[
            p(
                "kind",
                Kind::Choice {
                    options: &["pico", "arduino", "esp32"],
                },
            ),
            p("file", Kind::Path),
            opt("port", Kind::Path, ""),
            opt(
                "mcu",
                Kind::Choice {
                    options: &["atmega328p", "atmega2560", "atmega32u4"],
                },
                "atmega328p",
            ),
            opt(
                "offset",
                Kind::Choice {
                    options: &["0x0", "0x1000", "0x10000"],
                },
                "0x0",
            ),
        ],
        mcp: Some((
            "mcu_flash",
            "Flash firmware already on the board (file path) into a microcontroller on its USB: Pico (UF2/ELF via picotool), Arduino (HEX via avrdude) or ESP32 (BIN via esptool). The user confirms it in the BoardIt window.",
        )),
        ..read(
            "mcu.flash",
            r##"f={{file}}; port={{port}}
[ -f "$f" ] || { echo "no such file: $f" >&2; exit 2; }
case {{kind}} in
  pico)
    command -v picotool >/dev/null || { echo "picotool is not installed" >&2; exit 3; }
    exec picotool load -v -x -f "$f" 2>&1 ;;
  arduino)
    command -v avrdude >/dev/null || { echo "avrdude is not installed" >&2; exit 3; }
    [ -n "$port" ] || { echo "choose the serial port" >&2; exit 2; }
    prog=arduino; baud=115200
    case {{mcu}} in atmega2560) prog=wiring;; atmega32u4) prog=avr109; baud=57600;; esac
    exec avrdude -v -p {{mcu}} -c "$prog" -P "$port" -b "$baud" -D -U "flash:w:$f:a" 2>&1 ;;
  esp32)
    t=$(command -v esptool || command -v esptool.py) || { echo "esptool is not installed" >&2; exit 3; }
    [ -n "$port" ] || { echo "choose the serial port" >&2; exit 2; }
    exec "$t" --port "$port" --baud 460800 write_flash {{offset}} "$f" 2>&1 ;;
esac"##,
        )
    },
    Recipe {
        stream: true,
        timeout_s: 86_400,
        params: &[
            p("port", Kind::Path),
            p(
                "baud",
                Kind::Choice {
                    options: &["9600", "115200", "57600", "230400", "74880"],
                },
            ),
        ],
        ..read(
            "mcu.monitor",
            r##"stty -F {{port}} {{baud}} raw -echo 2>&1 || exit 2
exec cat {{port}}"##,
        )
    },
    // ---------- Jetson power modes ----------
    Recipe {
        mcp: Some((
            "jetson_power",
            "Power modes of an NVIDIA Jetson (nvpmodel): the current one and the list from /etc/nvpmodel.conf. Empty on other boards.",
        )),
        ..read(
            "jetson.power",
            r##"command -v nvpmodel >/dev/null 2>&1 || { echo '{"present":false,"modes":[]}'; exit 0; }
q=$(nvpmodel -q 2>/dev/null)
cur=$(printf '%s\n' "$q" | sed -n 's/^NV Power Mode: *//p' | head -n1 | tr -d '"\\')
id=$(printf '%s\n' "$q" | sed -n '2p' | tr -dc 0-9)
modes=$(sed -n 's/.*POWER_MODEL ID=\([0-9]*\) NAME=\([^ >"\\]*\).*/{"id":\1,"name":"\2"}/p' /etc/nvpmodel.conf 2>/dev/null | paste -sd, -)
printf '{"present":true,"current":"%s","id":%s,"modes":[%s]}\n' "$cur" "${id:-null}" "$modes""##,
        )
    },
    Recipe {
        risk: Risk::Change,
        sudo: true,
        timeout_s: 60,
        params: &[p("mode", Kind::Int { min: 0, max: 31 })],
        mcp: Some((
            "jetson_power_set",
            "Switch an NVIDIA Jetson to another power mode (nvpmodel -m). Some modes need a reboot, which nvpmodel reports.",
        )),
        ..read(
            "jetson.power_set",
            r##"yes no | nvpmodel -m {{mode}} 2>&1; nvpmodel -q 2>&1 | head -n2"##,
        )
    },
    // ---------- Real-time clock (Pi 5) ----------
    Recipe {
        mcp: Some((
            "rtc_status",
            "The board's real-time clock: its time, whether network time sync is on, the backup battery voltage and charging (Pi 5), and a pending wake alarm.",
        )),
        ..read(
            "rtc.status",
            r##"python3 - <<'PY'
import glob, json, subprocess, time
def rd(p):
    try: return open(p).read().strip()
    except OSError: return None
rtc = "/sys/class/rtc/rtc0"
volt = rd(rtc + "/battery_voltage")
charge = rd(rtc + "/charging_voltage")
ts = subprocess.run(["timedatectl", "show", "-p", "NTPSynchronized", "-p", "NTP", "-p", "Timezone"], capture_output=True, text=True).stdout
kv = dict(l.split("=", 1) for l in ts.splitlines() if "=" in l)
wake = rd(rtc + "/wakealarm")
print(json.dumps({"present": rd(rtc + "/name") is not None, "name": rd(rtc + "/name"), "rtcTime": rd(rtc + "/since_epoch"),
                  "systemTime": int(time.time()), "ntp": kv.get("NTP") == "yes", "synced": kv.get("NTPSynchronized") == "yes",
                  "timezone": kv.get("Timezone"), "batteryUv": int(volt) if volt and volt.isdigit() else None,
                  "chargingUv": int(charge) if charge and charge.isdigit() else None,
                  "wakeAt": int(wake) if wake and wake.isdigit() else None}))
PY"##,
        )
    },
    Recipe {
        risk: Risk::Change,
        sudo: true,
        params: &[p(
            "on",
            Kind::Choice {
                options: &["yes", "no"],
            },
        )],
        ..read(
            "rtc.charging",
            r##"cfg=/boot/firmware/config.txt; [ -f "$cfg" ] || cfg=/boot/config.txt
cp -p "$cfg" "$cfg.boardit-$(date +%Y%m%d-%H%M%S)"
sed -i '/^dtparam=rtc_bbat_vchg=/d' "$cfg"
[ {{on}} = yes ] && printf '%s\n' 'dtparam=rtc_bbat_vchg=3000000' >> "$cfg"
sync; echo '{"ok":true,"reboot":true}'"##,
        )
    },
    Recipe {
        risk: Risk::Danger,
        sudo: true,
        drops_connection: true,
        params: &[p(
            "minutes",
            Kind::Int {
                min: 2,
                max: 10_080,
            },
        )],
        mcp: Some((
            "rtc_wake",
            "Shut the board down and have its real-time clock switch it back on after the given number of minutes (Pi 5). The user confirms it in the BoardIt window.",
        )),
        ..read(
            "rtc.wake",
            r##"w=/sys/class/rtc/rtc0/wakealarm
[ -w "$w" ] || { echo "this board has no RTC wake alarm" >&2; exit 2; }
m={{minutes}}; echo 0 > "$w"; echo "+$((m * 60))" > "$w"
echo '{"ok":true}'
( sleep 2; systemctl poweroff ) >/dev/null 2>&1 &"##,
        )
    },
    // ---------- Kiosk ----------
    Recipe {
        mcp: Some((
            "kiosk_status",
            "Whether the board's desktop starts a full-screen browser (kiosk mode) and with which settings.",
        )),
        ..read(
            "kiosk.status",
            r##"python3 - <<'PY'
import json, os, re, shutil
home = os.path.expanduser("~")
auto = os.path.join(home, ".config/labwc/autostart")
txt = open(auto).read() if os.path.exists(auto) else ""
m = re.search(r"# >>> boardit kiosk\n(.*?)# <<< boardit kiosk", txt, re.S)
cfg = {}
if m:
    for line in m.group(1).splitlines():
        if line.startswith("# cfg "):
            k, _, v = line[6:].partition("=")
            cfg[k] = v
print(json.dumps({"labwc": bool(shutil.which("labwc")), "on": bool(m), "config": cfg,
                  "browser": shutil.which("chromium") or shutil.which("chromium-browser"),
                  "ownAutostart": os.path.exists(auto)}))
PY"##,
        )
    },
    Recipe {
        risk: Risk::Change,
        params: &[
            p("url", Kind::Text { max: 2000 }),
            opt(
                "rotate",
                Kind::Choice {
                    options: &["normal", "90", "180", "270"],
                },
                "normal",
            ),
            opt(
                "cursor",
                Kind::Choice {
                    options: &["show", "hide"],
                },
                "hide",
            ),
            opt(
                "panel",
                Kind::Choice {
                    options: &["no", "yes"],
                },
                "no",
            ),
            opt(
                "blank",
                Kind::Choice {
                    options: &["no", "yes"],
                },
                "no",
            ),
        ],
        ..read(
            "kiosk.enable",
            r##"set -e
url={{url}}; rotate={{rotate}}; cursor={{cursor}}; panel={{panel}}; blank={{blank}}
case "$url" in http://*|https://*|file://*) ;; *) echo "the address must start with http://, https:// or file://" >&2; exit 2;; esac
b=$(command -v chromium || command -v chromium-browser) || { echo "Chromium is not installed" >&2; exit 3; }
d="$HOME/.config/labwc"; a="$d/autostart"; mkdir -p "$d"
[ -e "$a.boardit-orig" ] || { if [ -e "$a" ]; then cp -p "$a" "$a.boardit-orig"; else : > "$a.boardit-none"; touch "$a.boardit-orig"; fi; }
tmp=$(mktemp)
if [ -e "$a" ]; then sed '/^# >>> boardit kiosk$/,/^# <<< boardit kiosk$/d' "$a" > "$tmp"; fi
if [ "$panel" = yes ] && ! [ -s "$tmp" ]; then cat /etc/xdg/labwc/autostart > "$tmp" 2>/dev/null || true; fi
q=$(printf '%s' "$url" | sed "s/'/'\\\\''/g")
{
  echo "# >>> boardit kiosk"
  echo "# cfg url=$url"; echo "# cfg rotate=$rotate"; echo "# cfg cursor=$cursor"; echo "# cfg panel=$panel"; echo "# cfg blank=$blank"
  if [ "$rotate" != normal ]; then
    echo "sh -c 'sleep 1; o=\$(wlr-randr | awk \"/^[^ ]/{print \\\$1; exit}\"); wlr-randr --output \"\$o\" --transform $rotate' &"
  fi
  echo "$b --kiosk --noerrdialogs --disable-infobars --no-first-run --ozone-platform=wayland --password-store=basic --check-for-update-interval=31536000 '$q' &"
  echo "# <<< boardit kiosk"
} >> "$tmp"
mv "$tmp" "$a"
# Hidden cursor: a transparent cursor theme picked through labwc's environment file.
env="$d/environment"; touch "$env"
sed -i '/^# boardit kiosk cursor$/,+1d' "$env"
if [ "$cursor" = hide ]; then
  t="$HOME/.local/share/icons/boardit-hidden/cursors"; mkdir -p "$t"
  python3 -c "import struct,sys; sys.stdout.buffer.write(b'Xcur'+struct.pack('<3I',16,0x10000,1)+struct.pack('<3I',0xfffd0002,1,28)+struct.pack('<9I',36,0xfffd0002,1,1,1,1,0,0,0)+b'\0\0\0\0')" > "$t/default"
  for n in left_ptr arrow pointer hand1 hand2 text xterm watch wait progress crosshair grab grabbing move not-allowed help col-resize row-resize top_left_arrow; do ln -sf default "$t/$n"; done
  printf '[Icon Theme]\nName=boardit-hidden\n' > "$HOME/.local/share/icons/boardit-hidden/index.theme"
  printf '%s\n%s\n' '# boardit kiosk cursor' 'XCURSOR_THEME=boardit-hidden' >> "$env"
fi
if command -v raspi-config >/dev/null; then
  if [ "$blank" = yes ]; then sudo -n raspi-config nonint do_blanking 0 2>/dev/null || true; else sudo -n raspi-config nonint do_blanking 1 2>/dev/null || true; fi
fi
echo '{"ok":true,"relogin":true}'"##,
        )
    },
    Recipe {
        risk: Risk::Change,
        ..read(
            "kiosk.disable",
            r##"d="$HOME/.config/labwc"; a="$d/autostart"
if [ -e "$a.boardit-none" ]; then rm -f "$a" "$a.boardit-none" "$a.boardit-orig"
elif [ -e "$a.boardit-orig" ]; then mv -f "$a.boardit-orig" "$a"
elif [ -e "$a" ]; then sed -i '/^# >>> boardit kiosk$/,/^# <<< boardit kiosk$/d' "$a"; fi
[ -e "$d/environment" ] && sed -i '/^# boardit kiosk cursor$/,+1d' "$d/environment"
rm -rf "$HOME/.local/share/icons/boardit-hidden"
echo '{"ok":true,"relogin":true}'"##,
        )
    },
    // ---------- Scheduler ----------
    Recipe {
        mcp: Some((
            "scheduler_list",
            "Scheduled jobs of the board: the user's crontab (jobs added by BoardIt carry an id and their last run) and systemd timers.",
        )),
        ..read(
            "sched.list",
            r##"python3 - <<'PY'
import json, os, re, subprocess
r = subprocess.run(["crontab", "-l"], capture_output=True, text=True)
lines = r.stdout.splitlines() if r.returncode == 0 else []
jobs, pending = [], None
for line in lines:
    m = re.match(r"#\s*boardit:(\w+)\s*(.*)$", line)
    if m:
        pending = (m.group(1), m.group(2)); continue
    s = line.strip()
    off = s.startswith("#") and pending is not None
    body = s.lstrip("#").strip() if off else s
    if not body or (s.startswith("#") and not off) or "=" in body.split()[0]:
        pending = None; continue
    parts = body.split(None, 1 if body.startswith("@") else 5)
    sched = parts[0] if body.startswith("@") else " ".join(parts[:5])
    cmd = parts[-1] if len(parts) > (1 if body.startswith("@") else 5) else ""
    job = {"schedule": sched, "command": cmd, "enabled": not off}
    if pending:
        jid = pending[0]
        job.update(id=jid, title=pending[1])
        sh = os.path.expanduser(f"~/.local/share/boardit/jobs/{jid}.sh")
        if os.path.exists(sh):
            raw = open(sh).read().split("\n# --- command ---\n", 1)[-1]
            job["command"] = "\n".join(l[2:] if l.startswith("# ") else l.lstrip("#") for l in raw.splitlines()).strip()
        log = os.path.expanduser(f"~/.cache/boardit/jobs/{jid}.log")
        if os.path.exists(log):
            tail = open(log, errors="replace").read()[-4000:]
            runs = re.findall(r"=== start (\S+ \S+)", tail)
            codes = re.findall(r"=== exit (\d+)", tail)
            job["lastRun"] = runs[-1] if runs else None
            job["lastCode"] = int(codes[-1]) if codes else None
    jobs.append(job); pending = None
t = subprocess.run(["systemctl", "list-timers", "--all", "--output=json", "--no-pager"], capture_output=True, text=True)
try:
    timers = [{"unit": x.get("unit"), "activates": x.get("activates"), "next": x.get("next"), "last": x.get("last")} for x in json.loads(t.stdout or "[]")]
except ValueError:
    timers = []
print(json.dumps({"jobs": jobs, "timers": timers}))
PY"##,
        )
    },
    Recipe {
        risk: Risk::Change,
        params: &[
            p("title", Kind::Text { max: 120 }),
            p("schedule", Kind::Text { max: 120 }),
            p("command", Kind::Text { max: 4000 }),
        ],
        mcp: Some((
            "scheduler_add",
            "Add a job to the board's crontab. schedule is 5 cron fields (\"0 7 * * *\") or @reboot/@hourly/@daily/@weekly; output and exit codes are logged so the run history shows up in BoardIt. The user confirms it in the BoardIt window.",
        )),
        ..read(
            "sched.add",
            r##"set -e
title={{title}}; sched={{schedule}}; cmd={{command}}
printf '%s' "$sched" | grep -Eq '^(@(reboot|hourly|daily|weekly|monthly|yearly)|([0-9*/,-]+ ){4}[0-9A-Za-z*/,-]+)$' || { echo "bad schedule: $sched" >&2; exit 2; }
case "$title" in *"
"*) echo "the title must be one line" >&2; exit 2;; esac
id=$(head -c4 /dev/urandom | od -An -tx1 | tr -d ' \n')
jd="$HOME/.local/share/boardit/jobs"; ld="$HOME/.cache/boardit/jobs"; mkdir -p "$jd" "$ld"
{ printf '#!/bin/sh\necho "=== start $(date "+%%F %%T")"\n( %s\n)\necho "=== exit $?"\nexit 0\n# --- command ---\n' "$cmd"; printf '%s\n' "$cmd" | sed 's/^/# /'; } > "$jd/$id.sh"
chmod +x "$jd/$id.sh"
{ crontab -l 2>/dev/null || true; printf '# boardit:%s %s\n%s /bin/sh %s >> %s 2>&1\n' "$id" "$title" "$sched" "$jd/$id.sh" "$ld/$id.log"; } | crontab -
echo "{\"ok\":true,\"id\":\"$id\"}""##,
        )
    },
    Recipe {
        risk: Risk::Change,
        params: &[
            p("id", Kind::Name),
            p(
                "action",
                Kind::Choice {
                    options: &["remove", "enable", "disable"],
                },
            ),
        ],
        ..read(
            "sched.change",
            r##"id={{id}}; act={{action}}
crontab -l 2>/dev/null | python3 -c '
import re, sys
jid, act = sys.argv[1], sys.argv[2]
lines = sys.stdin.read().splitlines(); out = []; i = 0; found = False
while i < len(lines):
    l = lines[i]
    if re.match(r"#\s*boardit:" + re.escape(jid) + r"\b", l) and i + 1 < len(lines):
        found = True; job = lines[i + 1].lstrip("#").lstrip()
        if act != "remove":
            out.append(l); out.append(job if act == "enable" else "#" + job)
        i += 2; continue
    out.append(l); i += 1
if not found:
    sys.exit("no such job")
sys.stdout.write("\n".join(out) + ("\n" if out else ""))
' "$id" "$act" > "/tmp/boardit-cron-$$" || { rm -f "/tmp/boardit-cron-$$"; exit 2; }
crontab "/tmp/boardit-cron-$$"; rm -f "/tmp/boardit-cron-$$"
[ "$act" = remove ] && rm -f "$HOME/.local/share/boardit/jobs/$id.sh" "$HOME/.cache/boardit/jobs/$id.log"
echo '{"ok":true}'"##,
        )
    },
    Recipe {
        risk: Risk::Change,
        stream: true,
        timeout_s: 3600,
        params: &[p("id", Kind::Name)],
        ..read(
            "sched.run",
            r##"f="$HOME/.local/share/boardit/jobs/"{{id}}".sh"
[ -f "$f" ] || { echo "no such job" >&2; exit 2; }
/bin/sh "$f" 2>&1 | tee -a "$HOME/.cache/boardit/jobs/"{{id}}".log""##,
        )
    },
    Recipe {
        params: &[p("id", Kind::Name)],
        ..read(
            "sched.log",
            r##"tail -c 20000 "$HOME/.cache/boardit/jobs/"{{id}}".log" 2>/dev/null || true"##,
        )
    },
    // ---------- Scripts ----------
    Recipe {
        risk: Risk::Change,
        stream: true,
        timeout_s: 86_400,
        params: &[
            p("code", Kind::Text { max: 200_000 }),
            opt(
                "lang",
                Kind::Choice {
                    options: &["python", "sh"],
                },
                "python",
            ),
            opt("python", Kind::Path, "python3"),
            opt("cwd", Kind::Path, "~"),
            opt("args", Kind::Text { max: 2000 }, ""),
            opt(
                "debug",
                Kind::Choice {
                    options: &["no", "yes"],
                },
                "no",
            ),
        ],
        mcp: Some((
            "script_run",
            "Run a Python (default) or shell script on the board and return its output (the window shows it live). python may point to a venv interpreter; debug=yes waits for a debugger on 127.0.0.1:5678 (debugpy). The user confirms it in the BoardIt window.",
        )),
        ..read(
            "script.run",
            r##"if [ {{debug}} = yes ]; then
  # A fixed folder: the debugger's path mapping points at it.
  d="$HOME/.cache/boardit/run"; rm -rf "$d"; mkdir -p "$d"
else
  d=$(mktemp -d /tmp/boardit-run-XXXXXX)
  trap 'rm -rf "$d"' EXIT
fi
cwd={{cwd}}; case "$cwd" in "~") cwd="$HOME";; "~/"*) cwd="$HOME/${cwd#\~/}";; esac
py={{python}}; case "$py" in "~/"*) py="$HOME/${py#\~/}";; esac
cd "$cwd" 2>/dev/null || { echo "no such folder: $cwd" >&2; exit 2; }
if [ {{lang}} = python ]; then
  printf '%s\n' {{code}} > "$d/main.py"
  if [ {{debug}} = yes ]; then
    "$py" -c 'import debugpy' 2>/dev/null || { echo "debugpy is not installed for $py (pip install debugpy)" >&2; exit 3; }
    echo ">>> folder: $d"
    echo ">>> waiting for the debugger on 127.0.0.1:5678"
    eval "set -- {{args}}"; exec "$py" -u -m debugpy --listen 127.0.0.1:5678 --wait-for-client "$d/main.py" "$@"
  fi
  eval "set -- {{args}}"; "$py" -u "$d/main.py" "$@"
else
  printf '%s\n' {{code}} > "$d/main.sh"
  eval "set -- {{args}}"; sh "$d/main.sh" "$@"
fi"##,
        )
    },
    // ---------- Python environments ----------
    Recipe {
        mcp: Some((
            "python_envs",
            "Python on the board: the system interpreter and every virtual environment (pyvenv.cfg) under the home folder, with Python versions.",
        )),
        ..read(
            "py.envs",
            r##"python3 - <<'PY'
import glob, json, os, subprocess
home = os.path.expanduser("~")
def ver(py):
    try:
        return subprocess.run([py, "-c", "import sys;print(sys.version.split()[0])"], capture_output=True, text=True, timeout=10).stdout.strip()
    except Exception:
        return None
envs = [{"path": "/usr/bin/python3", "python": "/usr/bin/python3", "version": ver("/usr/bin/python3"), "system": True, "systemSite": True}]
seen = set()
for cfg in glob.glob(home + "/**/pyvenv.cfg", recursive=True):
    d = os.path.dirname(cfg)
    if d.count("/") - home.count("/") > 5 or "/." in d[len(home):] and "/.venv" not in d[len(home):]:
        continue
    if d in seen:
        continue
    seen.add(d)
    conf = {}
    for line in open(cfg, errors="replace"):
        if "=" in line:
            k, v = line.split("=", 1)
            conf[k.strip()] = v.strip()
    py = d + "/bin/python"
    envs.append({"path": d, "python": py, "version": conf.get("version") or ver(py), "system": False,
                 "systemSite": conf.get("include-system-site-packages") == "true"})
print(json.dumps(envs))
PY"##,
        )
    },
    Recipe {
        params: &[opt("python", Kind::Path, "python3")],
        mcp: Some((
            "pip_list",
            "Python packages installed for an interpreter on the board (default the system python3; pass a venv's bin/python).",
        )),
        ..read(
            "py.pip_list",
            r##"py={{python}}; case "$py" in "~/"*) py="$HOME/${py#\~/}";; esac
"$py" -m pip list --format=json --disable-pip-version-check 2>/dev/null || echo '[]'"##,
        )
    },
    Recipe {
        risk: Risk::Change,
        stream: true,
        timeout_s: 3600,
        params: &[
            p(
                "action",
                Kind::Choice {
                    options: &["install", "uninstall", "requirements", "upgrade"],
                },
            ),
            opt("python", Kind::Path, "python3"),
            opt("packages", Kind::Text { max: 2000 }, ""),
            opt("file", Kind::Path, ""),
        ],
        ..read(
            "py.pip",
            r##"py={{python}}; case "$py" in "~/"*) py="$HOME/${py#\~/}";; esac
pk={{packages}}
case "$pk" in *[!A-Za-z0-9._\[\],=\<\>~!\ -]*) echo "bad package list" >&2; exit 2;; esac
sys=""
# The system interpreter is managed by apt: pip needs --break-system-packages there, and --user.
case "$py" in python3|/usr/bin/python3) sys="--user --break-system-packages";; esac
case {{action}} in
  install) "$py" -m pip install $sys --disable-pip-version-check $pk;;
  upgrade) "$py" -m pip install $sys --upgrade --disable-pip-version-check $pk;;
  uninstall) "$py" -m pip uninstall -y $([ -n "$sys" ] && echo --break-system-packages) $pk;;
  requirements) f={{file}}; case "$f" in "~/"*) f="$HOME/${f#\~/}";; esac
    [ -f "$f" ] || { echo "no such file: $f" >&2; exit 2; }
    "$py" -m pip install $sys --disable-pip-version-check -r "$f";;
esac"##,
        )
    },
    Recipe {
        risk: Risk::Change,
        stream: true,
        timeout_s: 900,
        params: &[
            p("path", Kind::Path),
            opt(
                "system_site",
                Kind::Choice {
                    options: &["yes", "no"],
                },
                "yes",
            ),
        ],
        ..read(
            "py.venv_create",
            r##"d={{path}}; case "$d" in "~/"*) d="$HOME/${d#\~/}";; esac
[ -e "$d/pyvenv.cfg" ] && { echo "already a venv: $d" >&2; exit 2; }
python3 -c 'import venv' 2>/dev/null || { echo "python3-venv is not installed" >&2; exit 3; }
if [ {{system_site}} = yes ]; then python3 -m venv --system-site-packages "$d"; else python3 -m venv "$d"; fi
echo "created $d ($("$d/bin/python" --version))""##,
        )
    },
    // ---------- Programs from the System canvas ----------
    // A program BoardIt deployed runs under the name boardit-<system>-<node>: started in the
    // background ("run", until a reboot) or as a systemd service (starts with the board).
    Recipe {
        risk: Risk::Change,
        timeout_s: 60,
        params: &[
            p("unit", Kind::Name),
            p("file", Kind::Path),
            opt("python", Kind::Path, "python3"),
        ],
        ..read(
            "app.run",
            r##"u={{unit}}; case "$u" in boardit-*) ;; *) echo "not a BoardIt program: $u" >&2; exit 2;; esac
case "$u" in *[!a-z0-9-]*) echo "bad name: $u" >&2; exit 2;; esac
f={{file}}; case "$f" in "~/"*) f="$HOME/${f#\~/}";; esac
py={{python}}; case "$py" in "~/"*) py="$HOME/${py#\~/}";; esac
[ -x "$py" ] || py=$(command -v python3)
[ -f "$f" ] || { echo "no such file: $f" >&2; exit 2; }
if systemctl is-active --quiet "$u.service" 2>/dev/null; then
  echo "$u runs as a service: restart it there, or remove the service first" >&2; exit 4
fi
d="$HOME/.cache/boardit"; mkdir -p "$d"
[ -f "$d/$u.pid" ] && kill "$(cat "$d/$u.pid")" 2>/dev/null && sleep 1
(cd "$(dirname "$f")" && exec setsid nohup "$py" -u "$f" > "$d/$u.log" 2>&1 < /dev/null) &
echo $! > "$d/$u.pid"
sleep 2
if kill -0 "$(cat "$d/$u.pid")" 2>/dev/null; then s=active; else s=failed; fi
printf '{"state":"%s","log":"%s"}\n' "$s" "$d/$u.log"
[ $s = active ] || { tail -n 20 "$d/$u.log" >&2; exit 1; }"##,
        )
    },
    Recipe {
        params: &[p("unit", Kind::Name)],
        ..read(
            "app.status",
            r##"u={{unit}}; case "$u" in *[!a-z0-9-]*) exit 2;; esac
d="$HOME/.cache/boardit"
mode=none; state=inactive; since=""
if [ -f "/etc/systemd/system/$u.service" ]; then
  mode=service; state=$(systemctl is-active "$u.service" 2>/dev/null)
  since=$(systemctl show -p ActiveEnterTimestamp --value "$u.service" 2>/dev/null)
elif [ -f "$d/$u.pid" ]; then
  mode=run
  if kill -0 "$(cat "$d/$u.pid")" 2>/dev/null; then state=active; else state=failed; fi
fi
printf '{"mode":"%s","state":"%s","since":"%s"}\n' "$mode" "$state" "$since""##,
        )
    },
    Recipe {
        risk: Risk::Change,
        params: &[p("unit", Kind::Name)],
        ..read(
            "app.stop",
            r##"u={{unit}}; case "$u" in boardit-*) ;; *) exit 2;; esac
case "$u" in *[!a-z0-9-]*) exit 2;; esac
d="$HOME/.cache/boardit"
[ -f "$d/$u.pid" ] && kill "$(cat "$d/$u.pid")" 2>/dev/null
rm -f "$d/$u.pid"
echo '{"ok":true}'"##,
        )
    },
    Recipe {
        stream: true,
        timeout_s: 86_400,
        params: &[
            p("unit", Kind::Name),
            opt("lines", Kind::Int { min: 0, max: 5000 }, "200"),
        ],
        ..read(
            "app.log_follow",
            r##"u={{unit}}; case "$u" in *[!a-z0-9-]*) exit 2;; esac
if [ -f "/etc/systemd/system/$u.service" ]; then
  exec journalctl -f -n {{lines}} -o cat --no-pager -u "$u.service"
fi
f="$HOME/.cache/boardit/$u.log"; [ -f "$f" ] || { echo "no log yet: $u" >&2; exit 2; }
exec tail -n {{lines}} -F "$f""##,
        )
    },
    Recipe {
        risk: Risk::Change,
        sudo: true,
        timeout_s: 90,
        params: &[
            p("unit", Kind::Name),
            p("file", Kind::Path),
            opt("python", Kind::Path, "python3"),
            opt("title", Kind::Text { max: 120 }, "BoardIt program"),
        ],
        ..read(
            "app.service_install",
            r##"u={{unit}}; case "$u" in boardit-*) ;; *) echo "not a BoardIt program: $u" >&2; exit 2;; esac
case "$u" in *[!a-z0-9-]*) echo "bad name: $u" >&2; exit 2;; esac
usr=${SUDO_USER:-}
[ -n "$usr" ] && [ "$usr" != root ] || { echo "run it as the board user through sudo" >&2; exit 2; }
uh=$(getent passwd "$usr" | cut -d: -f6)
f={{file}}; case "$f" in "~/"*) f="$uh/${f#\~/}";; esac
py={{python}}; case "$py" in "~/"*) py="$uh/${py#\~/}";; esac
[ -x "$py" ] || py=$(command -v python3)
[ -f "$f" ] || { echo "no such file: $f" >&2; exit 2; }
t={{title}}; t=$(printf %s "$t" | tr -d '\r\n')
pf="$uh/.cache/boardit/$u.pid"; [ -f "$pf" ] && kill "$(cat "$pf")" 2>/dev/null; rm -f "$pf"
printf '[Unit]\nDescription=BoardIt: %s\nAfter=network-online.target\nWants=network-online.target\n\n[Service]\nUser=%s\nWorkingDirectory=%s\nExecStart="%s" -u "%s"\nRestart=on-failure\nRestartSec=3\n\n[Install]\nWantedBy=multi-user.target\n' \
  "$t" "$usr" "$(dirname "$f")" "$py" "$f" > "/etc/systemd/system/$u.service"
systemctl daemon-reload && systemctl enable --now "$u.service" >/dev/null 2>&1
sleep 2
s=$(systemctl is-active "$u.service")
printf '{"state":"%s"}\n' "$s"
[ "$s" = active ] || { journalctl -n 20 -o cat --no-pager -u "$u.service" >&2; exit 1; }"##,
        )
    },
    Recipe {
        risk: Risk::Change,
        sudo: true,
        params: &[p("unit", Kind::Name)],
        ..read(
            "app.service_remove",
            r##"u={{unit}}; case "$u" in boardit-*) ;; *) exit 2;; esac
case "$u" in *[!a-z0-9-]*) exit 2;; esac
systemctl disable --now "$u.service" >/dev/null 2>&1
rm -f "/etc/systemd/system/$u.service"
systemctl daemon-reload
echo '{"ok":true}'"##,
        )
    },
    Recipe {
        params: &[
            opt("python", Kind::Path, "python3"),
            p("modules", Kind::Text { max: 2000 }),
        ],
        ..read(
            "app.deps",
            r##"py={{python}}; case "$py" in "~/"*) py="$HOME/${py#\~/}";; esac
[ -x "$py" ] || py=$(command -v python3)
m={{modules}}
case "$m" in *[!A-Za-z0-9_.\ ]*) echo "bad module list" >&2; exit 2;; esac
"$py" -c 'import importlib.util, json, sys; print(json.dumps({"python": sys.executable, "missing": [m for m in sys.argv[1:] if importlib.util.find_spec(m) is None]}))' $m"##,
        )
    },
    Recipe {
        params: &[p("file", Kind::Path)],
        ..read(
            "app.hash",
            r##"f={{file}}; case "$f" in "~/"*) f="$HOME/${f#\~/}";; esac
if [ -f "$f" ]; then printf '{"sha256":"%s"}\n' "$(sha256sum "$f" | cut -d' ' -f1)"; else echo '{"sha256":null}'; fi"##,
        )
    },
    // ---------- Network from the board ----------
    Recipe {
        params: &[opt("host", Kind::Name, "1.1.1.1")],
        mcp: Some((
            "net_ping",
            "Ping a host from the board (default 1.1.1.1) and check DNS: is the board online, and how good is its link.",
        )),
        ..read(
            "net.ping",
            r##"h={{host}}
out=$(ping -c 4 -i 0.3 -W 2 "$h" 2>&1); code=$?
loss=$(printf '%s' "$out" | grep -o '[0-9.]*% packet loss' | cut -d% -f1)
rtt=$(printf '%s' "$out" | grep -o 'rtt[^=]*= [0-9./]*' | awk -F'= ' '{print $2}')
dns=false; getent hosts raspberrypi.com >/dev/null 2>&1 && dns=true
gw=$(ip route show default 2>/dev/null | awk '{print $3; exit}')
printf '{"host":"%s","ok":%s,"loss":%s,"rtt":"%s","dns":%s,"gateway":"%s"}\n' "$h" "$([ $code = 0 ] && echo true || echo false)" "${loss:-100}" "$rtt" "$dns" "$gw""##,
        )
    },
    // ---------- HDMI-CEC ----------
    Recipe {
        ..read(
            "cec.status",
            r##"command -v cec-ctl >/dev/null || { echo '{"tool":false,"ports":[]}'; exit 0; }
python3 - <<'PY'
import glob, json, subprocess
ports = []
for dev in sorted(glob.glob("/dev/cec[0-9]")):
    r = subprocess.run(["cec-ctl", "-d", dev, "--playback", "-S", "--skip-info"], capture_output=True, text=True, timeout=15)
    tv = None
    for line in r.stdout.splitlines():
        l = line.strip()
        if l.startswith("System Information for device 0") or "(TV)" in l:
            tv = tv or {}
        if tv is not None and "OSD name" in l:
            tv["name"] = l.split(":", 1)[1].strip().strip("'")
        if tv is not None and "Power Status" in l:
            tv["power"] = l.split(":", 1)[1].strip()
    phys = None
    for line in r.stdout.splitlines():
        if "Physical Address" in line and phys is None:
            phys = line.split(":", 1)[1].strip()
    ports.append({"dev": dev, "physical": phys, "tv": tv, "connected": phys not in (None, "f.f.f.f")})
print(json.dumps({"tool": True, "ports": ports}))
PY"##,
        )
    },
    Recipe {
        risk: Risk::Change,
        params: &[
            p(
                "action",
                Kind::Choice {
                    options: &["on", "standby", "input", "volup", "voldown", "mute"],
                },
            ),
            opt(
                "dev",
                Kind::Choice {
                    options: &["/dev/cec0", "/dev/cec1"],
                },
                "/dev/cec0",
            ),
        ],
        mcp: Some((
            "cec_action",
            "Control the TV on the board's HDMI over CEC: on, standby, input (switch the TV to the board), volup, voldown, mute.",
        )),
        ..read(
            "cec.action",
            r##"d={{dev}}
cec-ctl -d "$d" --playback -S >/dev/null 2>&1 || { echo "no CEC on $d (is a TV connected?)" >&2; exit 3; }
pa=$(cec-ctl -d "$d" | awk -F': *' '/Physical Address/{print $2; exit}')
case {{action}} in
  on) cec-ctl -d "$d" --to 0 --image-view-on;;
  standby) cec-ctl -d "$d" --to 0 --standby;;
  input) cec-ctl -d "$d" --to 0 --image-view-on; cec-ctl -d "$d" --to 15 --active-source phys-addr="$pa";;
  volup) cec-ctl -d "$d" --to 5 --user-control-pressed ui-cmd=volume-up --user-control-released 2>/dev/null || cec-ctl -d "$d" --to 0 --user-control-pressed ui-cmd=volume-up --user-control-released;;
  voldown) cec-ctl -d "$d" --to 5 --user-control-pressed ui-cmd=volume-down --user-control-released 2>/dev/null || cec-ctl -d "$d" --to 0 --user-control-pressed ui-cmd=volume-down --user-control-released;;
  mute) cec-ctl -d "$d" --to 5 --user-control-pressed ui-cmd=mute --user-control-released 2>/dev/null || cec-ctl -d "$d" --to 0 --user-control-pressed ui-cmd=mute --user-control-released;;
esac >/dev/null 2>&1 && echo '{"ok":true}' || { echo "the TV did not take the command" >&2; exit 4; }"##,
        )
    },
    // ---------- Bluetooth ----------
    Recipe {
        timeout_s: 40,
        params: &[opt("seconds", Kind::Int { min: 3, max: 30 }, "8")],
        mcp: Some((
            "bt_scan",
            "Scan for Bluetooth devices near the board (BLE and classic) with signal strength; also lists paired ones.",
        )),
        ..read(
            "bt.scan",
            r##"command -v bluetoothctl >/dev/null || { echo 'bluetoothctl is not installed' >&2; exit 4; }
bluetoothctl show 2>/dev/null | grep -q 'Powered: yes' || { echo 'Bluetooth is off or missing on the board' >&2; exit 3; }
n={{seconds}}
log=$(mktemp); trap 'rm -f "$log"' EXIT
timeout $((n + 5)) bluetoothctl --timeout "$n" scan on >"$log" 2>&1
BT_LOG="$log" python3 - <<'PY'
import json, os, re, subprocess
seen = {}
for l in open(os.environ["BT_LOG"], errors="replace"):
    m = re.search(r"Device ([0-9A-F:]{17}) RSSI: .*?\((-?\d+)\)", l) or re.search(r"Device ([0-9A-F:]{17}) RSSI: (-?\d+)", l)
    if m:
        seen[m.group(1)] = int(m.group(2))
def run(*a):
    return subprocess.run(["bluetoothctl", *a], capture_output=True, text=True, timeout=10).stdout
paired = {l.split()[1] for l in run("devices", "Paired").splitlines() if l.startswith("Device ")}
out = []
for l in run("devices").splitlines():
    m = re.match(r"Device ([0-9A-F:]{17}) (.*)", l)
    if not m:
        continue
    mac, name = m.groups()
    info = run("info", mac)
    get = lambda k: (re.search(rf"^\s*{k}: (.*)$", info, re.M) or [None, None])[1]
    rssi = seen.get(mac)
    out.append({"mac": mac, "name": None if name.replace("-", ":") == mac else name, "rssi": rssi,
                "paired": mac in paired or get("Paired") == "yes", "connected": get("Connected") == "yes",
                "trusted": get("Trusted") == "yes", "icon": get("Icon")})
out.sort(key=lambda d: (not d["connected"], not d["paired"], -(d["rssi"] or -999)))
print(json.dumps(out))
PY"##,
        )
    },
    Recipe {
        risk: Risk::Change,
        timeout_s: 45,
        params: &[
            p(
                "action",
                Kind::Choice {
                    options: &[
                        "pair",
                        "connect",
                        "disconnect",
                        "trust",
                        "untrust",
                        "remove",
                    ],
                },
            ),
            p("mac", Kind::Name),
        ],
        ..read(
            "bt.action",
            r##"m={{mac}}
case "$m" in [0-9A-F][0-9A-F]:[0-9A-F][0-9A-F]:[0-9A-F][0-9A-F]:[0-9A-F][0-9A-F]:[0-9A-F][0-9A-F]:[0-9A-F][0-9A-F]) ;; *) echo "bad address" >&2; exit 2;; esac
out=$(timeout 40 bluetoothctl --timeout 30 {{action}} "$m" 2>&1); code=$?
printf '%s\n' "$out" | grep -v '^\[' | tail -n 3
[ $code = 0 ] && printf '%s' "$out" | grep -qiE 'fail|not available|error' && exit 3
exit $code"##,
        )
    },
    // ---------- AI accelerators ----------
    Recipe {
        mcp: Some((
            "ai_status",
            "AI hardware on the board: Hailo AI Kit/HAT (PCIe, firmware) and the Raspberry Pi AI Camera (IMX500), installed software and demo models.",
        )),
        ..read(
            "ai.status",
            r##"python3 - <<'PY'
import glob, json, os, shutil, subprocess
def run(*a, t=15):
    try:
        return subprocess.run(a, capture_output=True, text=True, timeout=t).stdout
    except Exception:
        return ""
pci = run("lspci")
hailo_pci = any("Hailo" in l for l in pci.splitlines())
hailo = {"pcie": hailo_pci, "device": os.path.exists("/dev/hailo0"), "tool": bool(shutil.which("hailortcli")), "firmware": None, "arch": None}
if hailo["tool"] and hailo["device"]:
    out = run("hailortcli", "fw-control", "identify")
    for l in out.splitlines():
        if "Firmware Version" in l: hailo["firmware"] = l.split(":", 1)[1].strip()
        if "Device Architecture" in l: hailo["arch"] = l.split(":", 1)[1].strip()
cams = run("rpicam-hello", "--list-cameras", t=20) if shutil.which("rpicam-hello") else ""
imx500 = "imx500" in cams
pk = run("dpkg-query", "-W", "-f", "${Package} ${Status}\n", "hailo-all", "imx500-all")
installed = [l.split()[0] for l in pk.splitlines() if "install ok installed" in l]
assets = sorted(os.path.basename(p) for p in glob.glob("/usr/share/rpi-camera-assets/*.json"))
demos = {"hailo-yolov8": "hailo_yolov8_inference.json", "hailo-yolov6": "hailo_yolov6_inference.json",
         "hailo-pose": "hailo_yolov8_pose.json", "imx500-ssd": "imx500_mobilenet_ssd.json", "imx500-posenet": "imx500_posenet.json"}
print(json.dumps({"hailo": hailo, "imx500": imx500, "packages": installed,
                  "demos": [k for k, f in demos.items() if f in assets]}))
PY"##,
        )
    },
    Recipe {
        risk: Risk::Change,
        sudo: true,
        stream: true,
        timeout_s: 3600,
        params: &[p(
            "package",
            Kind::Choice {
                options: &["hailo-all", "imx500-all"],
            },
        )],
        ..read(
            "ai.install",
            "export DEBIAN_FRONTEND=noninteractive\napt-get update && apt-get install -y {{package}} && echo '>>> installed: reboot the board to load the driver'",
        )
    },
    // ---------- Sound ----------
    Recipe {
        stream: true,
        timeout_s: 86_400,
        ..read(
            "audio.listen",
            r#"export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
command -v pw-record >/dev/null || { echo 'pw-record is not installed (PipeWire)' >&2; exit 4; }
exec pw-record -P '{ stream.capture.sink=true node.name=boardit-listen }' --raw --latency 60ms --rate 24000 --channels 1 --format s16 - 2>/dev/null"#,
        )
    },
    Recipe {
        risk: Risk::Change,
        stream: true,
        timeout_s: 86_400,
        ..read(
            "audio.speak",
            r#"export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
command -v pw-play >/dev/null || { echo 'pw-play is not installed (PipeWire)' >&2; exit 4; }
exec pw-play -P '{ node.name=boardit-mic }' --raw --latency 60ms --rate 24000 --channels 1 --format s16 - 2>/dev/null"#,
        )
    },
    // ---------- Card protection ----------
    Recipe {
        mcp: Some((
            "overlay_status",
            "Card protection on the board: read-only overlay file system (now and after reboot), journal in RAM or on the card, hardware watchdog.",
        )),
        ..read(
            "protect.status",
            r##"now=false; boot=false
findmnt -no FSTYPE / 2>/dev/null | grep -q overlay && now=true
if command -v raspi-config >/dev/null; then
  [ "$(raspi-config nonint get_overlay_conf 2>/dev/null)" = 0 ] && boot=true
fi
cl=/boot/firmware/cmdline.txt; [ -f "$cl" ] || cl=/boot/cmdline.txt
grep -qw 'overlayroot=tmpfs' "$cl" 2>/dev/null && boot=true
st=$(cat /etc/systemd/journald.conf /etc/systemd/journald.conf.d/*.conf 2>/dev/null | sed -n 's/^Storage=//p' | tail -n1)
[ -n "$st" ] || { [ -d /var/log/journal ] && st=persistent || st=volatile; }
wd=$(systemctl show -p RuntimeWatchdogUSec --value 2>/dev/null)
dev=false; [ -e /dev/watchdog ] && dev=true
ours=false; [ -f /etc/systemd/system.conf.d/boardit-watchdog.conf ] && ours=true
printf '{"overlayNow":%s,"overlayBoot":%s,"journal":"%s","watchdog":"%s","watchdogDevice":%s,"watchdogOurs":%s,"raspiConfig":%s}\n' \
  "$now" "$boot" "$st" "${wd:-0}" "$dev" "$ours" "$(command -v raspi-config >/dev/null && echo true || echo false)""##,
        )
    },
    Recipe {
        risk: Risk::Danger,
        sudo: true,
        timeout_s: 600,
        params: &[p(
            "on",
            Kind::Choice {
                options: &["on", "off"],
            },
        )],
        ..read(
            "protect.overlay",
            r##"command -v raspi-config >/dev/null || { echo 'raspi-config is missing' >&2; exit 4; }
if [ {{on}} = on ]; then
  raspi-config nonint enable_overlayfs >/dev/null || exit 3
else
  # With the overlay active the boot partition is read-only too: raspi-config remounts it.
  raspi-config nonint disable_overlayfs >/dev/null || exit 3
fi
echo '{"ok":true,"reboot":true}'"##,
        )
    },
    Recipe {
        risk: Risk::Change,
        sudo: true,
        params: &[p(
            "mode",
            Kind::Choice {
                options: &["volatile", "persistent"],
            },
        )],
        ..read(
            "protect.journal",
            r##"f=/etc/systemd/journald.conf.d/boardit.conf
mkdir -p /etc/systemd/journald.conf.d
if [ {{mode}} = volatile ]; then
  printf '# BoardIt: keep the journal in RAM to spare the card\n[Journal]\nStorage=volatile\nRuntimeMaxUse=32M\n' > "$f"
else
  rm -f "$f"
fi
systemctl restart systemd-journald && echo '{"ok":true}'"##,
        )
    },
    Recipe {
        risk: Risk::Change,
        sudo: true,
        params: &[p(
            "seconds",
            Kind::Choice {
                options: &["off", "15", "30", "60"],
            },
        )],
        ..read(
            "protect.watchdog",
            r##"f=/etc/systemd/system.conf.d/boardit-watchdog.conf
mkdir -p /etc/systemd/system.conf.d
case {{seconds}} in
  off) rm -f "$f";;
  *) printf '# BoardIt: reboot the board if it hangs\n[Manager]\nRuntimeWatchdogSec=%ss\nRebootWatchdogSec=2min\n' {{seconds}} > "$f";;
esac
systemctl daemon-reexec && systemctl show -p RuntimeWatchdogUSec --value | sed 's/.*/{"ok":true,"watchdog":"&"}/'"##,
        )
    },
    // ---------- Screen thumbnails ----------
    Recipe {
        params: &[opt(
            "width",
            Kind::Int {
                min: 160,
                max: 1920,
            },
            "480",
        )],
        mcp: Some((
            "wall_snapshot",
            "A small picture of the board's desktop (base64 JPEG or PNG in `data`, type in `mime`); `desktop: false` when the board has no graphical desktop.",
        )),
        ..read(
            "desktop.thumb",
            r##"export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
w=$(ls "$XDG_RUNTIME_DIR" 2>/dev/null | grep -m1 '^wayland-[0-9]*$')
[ -n "$w" ] || { echo '{"desktop":false}'; exit 0; }
command -v grim >/dev/null || { echo '{"desktop":false,"error":"grim is not installed"}'; exit 0; }
t=$(mktemp); trap 'rm -f "$t"' EXIT
n={{width}}
full=$(WAYLAND_DISPLAY=$w wlr-randr 2>/dev/null | awk '/current/ {print $1; exit}' | cut -dx -f1)
sc=$(awk -v n="$n" -v f="${full:-1920}" 'BEGIN { s = n / f; if (s > 1) s = 1; printf "%.3f", s }')
# Some grim builds have no JPEG: fall back to PNG.
if WAYLAND_DISPLAY=$w grim -t jpeg -q 60 -s "$sc" "$t" 2>/dev/null; then mime=jpeg
elif WAYLAND_DISPLAY=$w grim -t png -l 6 -s "$sc" "$t" 2>/dev/null; then mime=png
else echo '{"desktop":false,"error":"grim failed"}'; exit 0; fi
printf '{"desktop":true,"mime":"image/%s","data":"' "$mime"; base64 -w0 "$t"; printf '"}\n'"##,
        )
    },
];
