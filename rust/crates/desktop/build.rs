//! 将仓库的 packaging/BossWorkstation.ico 编为 Windows 资源并链接进 exe，
//! 使资源管理器/任务栏显示自定义图标；并在构建期解码为 32x32 RGBA 常量写入
//! OUT_DIR/icon_rgba.rs，供 window.rs 设置窗口图标（运行期不引入解码依赖）。
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

/// 解码并缩放后的窗口图标边长（像素）。
const ICON_SIZE: u32 = 32;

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

/// 构建期解码 ICO（image 取最大条目）并缩放到 ICON_SIZE，生成 RGBA 常量源码。
fn write_icon_rgba(ico: &Path, out: &Path) {
    let bytes = std::fs::read(ico).expect("读取图标文件 packaging/BossWorkstation.ico 失败");
    let decoded = image::load_from_memory_with_format(&bytes, image::ImageFormat::Ico)
        .expect("解码 ICO 失败");
    let rgba = image::imageops::resize(
        &decoded.to_rgba8(),
        ICON_SIZE,
        ICON_SIZE,
        image::imageops::FilterType::Lanczos3,
    );

    let mut src = String::new();
    writeln!(src, "pub const ICON_WIDTH: u32 = {ICON_SIZE};").unwrap();
    writeln!(src, "pub const ICON_HEIGHT: u32 = {ICON_SIZE};").unwrap();
    write!(src, "pub const ICON_RGBA: [u8; {}] = [", rgba.len()).unwrap();
    for (i, b) in rgba.as_raw().iter().enumerate() {
        if i % 32 == 0 {
            src.push('\n');
        }
        write!(src, "{b},").unwrap();
    }
    src.push_str("\n];\n");
    std::fs::write(out.join("icon_rgba.rs"), src).expect("写入 OUT_DIR/icon_rgba.rs 失败");
}

fn main() {
    println!("cargo:rerun-if-changed=../../../packaging/BossWorkstation.ico");
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let ico = manifest.join("../../../packaging/BossWorkstation.ico");
    let ico = ico
        .canonicalize()
        .expect("未找到图标文件 packaging/BossWorkstation.ico");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());

    write_icon_rgba(&ico, &out);

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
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
