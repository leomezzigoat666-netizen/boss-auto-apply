//! 将仓库的 packaging/BossWorkstation.ico 编为 Windows 资源并链接进 exe，
//! 使资源管理器/任务栏显示自定义图标。
use std::path::PathBuf;
use std::process::Command;

fn find_rc() -> Option<PathBuf> {
    if let Ok(v) = std::env::var("RC_EXE") {
        let p = PathBuf::from(v);
        if p.is_file() {
            return Some(p);
        }
    }
    let mut roots = Vec::new();
    if let Ok(sdk) = std::env::var("WindowsSdkDir") {
        roots.push(PathBuf::from(sdk).join("bin"));
    }
    roots.push(PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin"));

    let mut best: Option<(String, PathBuf)> = None;
    for root in roots {
        if let Ok(rd) = std::fs::read_dir(&root) {
            for e in rd.flatten() {
                let p = e.path().join("x64").join("rc.exe");
                if p.is_file() {
                    let name = e.file_name().to_string_lossy().to_string();
                    if best.as_ref().map_or(true, |(n, _)| &name > n) {
                        best = Some((name, p));
                    }
                }
            }
        }
    }
    best.map(|(_, p)| p)
}

fn main() {
    println!("cargo:rerun-if-changed=../../../packaging/BossWorkstation.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let ico = manifest.join("../../../packaging/BossWorkstation.ico");
    let ico = match ico.canonicalize() {
        Ok(p) => p,
        Err(e) => {
            println!("cargo:warning=未找到图标文件 packaging/BossWorkstation.ico: {e}");
            return;
        }
    };

    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let rc_path = out.join("app.rc");
    let res_path = out.join("app.res");
    // rc 文件内路径用正斜杠，避免反斜杠转义歧义。
    let ico_str = ico.to_string_lossy().replace('\\', "/");
    std::fs::write(&rc_path, format!("1 ICON \"{}\"\n", ico_str)).unwrap();

    let rc = find_rc().expect("未找到 Windows SDK rc.exe（需要 Windows SDK 以嵌入图标）");
    let status = Command::new(&rc)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res_path)
        .arg(&rc_path)
        .status()
        .expect("执行 rc.exe 失败");
    if !status.success() {
        panic!("rc.exe 编译图标资源失败: {status}");
    }
    println!("cargo:rustc-link-arg-bins={}", res_path.display());
}
