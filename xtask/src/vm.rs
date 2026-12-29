//! Ubuntu 26.04 in a virtual machine, for the package to be installed in and
//! taken out of: two monitors, drawn on the graphics card where there is
//! one. The image is Ubuntu's own; what is done in the machine is kept
//! beside it, and `target/vm/disk.qcow2` deleted begins it anew.

use std::fs;
use std::path::Path;
use std::process::Command;

use crate::{Result, deb, root, run};

const IMAGE: &str =
    "https://cloud-images.ubuntu.com/releases/26.04/release/ubuntu-26.04-server-cloudimg-amd64.img";
/// The desktop's whole installation, GNOME and its login with it.
const DISK: &str = "40G";
/// The machine's one person: its name is its password.
const PERSON: &str = "sinov";

pub fn boot() -> Result<()> {
    let folder = root().join("target/vm");
    fs::create_dir_all(&folder)?;
    let (image, disk) = (folder.join("ubuntu.img"), folder.join("disk.qcow2"));
    if !image.is_file() {
        let beside = folder.join("ubuntu.img.part");
        let fetch = Command::new("curl").args(["-fL", "-o"]).arg(&beside).arg(IMAGE).status()?;
        if !fetch.success() {
            return Err("Ubuntu's image does not come".into());
        }
        fs::rename(beside, &image)?;
    }
    if !disk.is_file() {
        let mut make = Command::new("qemu-img");
        make.args(["create", "-q", "-f", "qcow2", "-F", "qcow2", "-b"]).arg(&image);
        run(make.arg(&disk).arg(DISK))?;
    }
    let package = deb::build()?;
    let shared = folder.join("shared");
    fs::create_dir_all(&shared)?;
    fs::copy(&package, shared.join("bek-desktop.deb"))?;
    seed(&folder)?;
    println!("log in as {PERSON}, password {PERSON}; the package is /shared/bek-desktop.deb");
    run(&mut machine(&folder, &disk))
}

fn has_kvm() -> bool {
    fs::OpenOptions::new().read(true).write(true).open("/dev/kvm").is_ok()
}

fn machine(folder: &Path, disk: &Path) -> Command {
    let mut qemu = Command::new("qemu-system-x86_64");
    if has_kvm() {
        qemu.args(["-enable-kvm", "-cpu", "host"]);
    } else {
        eprintln!("xtask: no /dev/kvm: the machine is many times slower");
        qemu.args(["-cpu", "max"]);
    }
    qemu.args(["-machine", "q35", "-smp", "4", "-m", "6G"]);
    qemu.arg("-drive").arg(format!("file={},if=virtio", disk.display()));
    qemu.arg("-drive").arg(format!(
        "file={},if=virtio,format=raw,readonly=on",
        folder.join("seed.img").display()
    ));
    qemu.arg("-virtfs").arg(format!(
        "local,path={},mount_tag=shared,security_model=none,readonly=on",
        folder.join("shared").display()
    ));
    qemu.args(["-device", "virtio-vga-gl,max_outputs=2", "-display", "gtk,gl=on"]);
    qemu.args(["-device", "virtio-tablet", "-device", "virtio-keyboard"]);
    qemu.args(["-audiodev", "pipewire,id=sound", "-device", "virtio-sound-pci,audiodev=sound"]);
    qemu.args(["-nic", "user,model=virtio-net-pci,hostfwd=tcp:127.0.0.1:2226-:22"]);
    qemu
}

/// What the machine does as it first begins: its person, and Ubuntu's own
/// desktop.
fn seed(folder: &Path) -> Result<()> {
    let user = format!(
        "#cloud-config\nhostname: bek\nssh_pwauth: true\npassword: {PERSON}\n\
         chpasswd: {{expire: false}}\nuser: {PERSON}\npackage_update: true\n\
         packages: [ubuntu-desktop-minimal]\n\
         mounts: [[shared, /shared, 9p, \"trans=virtio,ro,nofail\"]]\n\
         power_state: {{mode: reboot}}\n"
    );
    let (data, meta) = (folder.join("user-data"), folder.join("meta-data"));
    fs::write(&data, user)?;
    fs::write(&meta, "instance-id: bek\n")?;
    let mut make = Command::new("cloud-localds");
    run(make.arg(folder.join("seed.img")).arg(data).arg(meta))
}
