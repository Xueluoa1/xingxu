use std::{env, fs, path::PathBuf};
// Compile once on the build host. Keep the Windows shader compiler and
// its scratch allocations out of the desktop process.
#[cfg(windows)]
fn shaders(out:&std::path::Path) {
    use windows::{core::{s,PCSTR},Win32::Graphics::Direct3D::Fxc::*};
    let src=include_bytes!("src/island_native/sdf_shader.hlsl");
    for (entry,model,file) in [(s!("vs"),s!("vs_5_0"),"vs.cso"),(s!("ps"),s!("ps_5_0"),"ps.cso")] {
        let (mut blob,mut errors)=(None,None);
        unsafe{
            if let Err(e)=D3DCompile(src.as_ptr().cast(),src.len(),PCSTR::null(),None,None,entry,model,
                D3DCOMPILE_OPTIMIZATION_LEVEL3,0,&mut blob,Some(&mut errors)) {
                if let Some(msg)=errors{
                    let bytes=std::slice::from_raw_parts(msg.GetBufferPointer().cast(),msg.GetBufferSize());
                    panic!("{}",String::from_utf8_lossy(bytes));
                }
                panic!("{e}");
            }
            let blob=blob.unwrap();
            let bytes:&[u8]=std::slice::from_raw_parts(blob.GetBufferPointer().cast(),blob.GetBufferSize());
            fs::write(out.join(file),bytes).unwrap();
        }
    }
}
fn main() {
    println!("cargo:rerun-if-changed=src/island_native/sdf_shader.hlsl");
    println!("cargo:rustc-check-cfg=cfg(baked_shader)");
    #[cfg(windows)] {
        shaders(&PathBuf::from(env::var_os("OUT_DIR").unwrap()));
        println!("cargo:rustc-cfg=baked_shader");
    }
    println!("cargo:rerun-if-changed=assets/ui");
    println!("cargo:rerun-if-changed=assets/logo.png");
    let mut index = String::from("match path {\n");
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64")
    {
        println!("cargo:rerun-if-changed=assets/app.rc");
        println!("cargo:rerun-if-changed=assets/app.manifest");
        println!("cargo:rerun-if-changed=assets/icon.ico");
        println!("cargo:rerun-if-env-changed=WINDRES");
        let version = env!("CARGO_PKG_VERSION");
        let res_dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
        let rc = res_dir.join("app.rc");
        let source = fs::read_to_string(root.join("assets/app.rc")).unwrap()
            .replace("@VERSION_NUM@", &format!("{},0", version.replace('.', ",")))
            .replace("@VERSION@",version);
        fs::write(&rc, source).unwrap();
        let msvc = env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
        let obj = res_dir.join(if msvc { "app.res" } else { "app-res.obj" });
        let mut cmd = if msvc {
            // app.rc already contains the process manifest (resource 1).
            println!("cargo:rustc-link-arg=/MANIFEST:NO");
            let mut c=std::process::Command::new("rc.exe");
            c.args(["/nologo","/fo"]).arg(&obj).arg(&rc);
            c
        } else {
            let mut c=std::process::Command::new(env::var_os("WINDRES").unwrap_or_else(|| "x86_64-w64-mingw32-windres".into()));
            c.arg("-i").arg(&rc).args(["-O","coff","-o"]).arg(&obj);
            c
        };
        assert!(cmd.current_dir(root.join("assets")).status().expect("Windows resource compiler unavailable").success());
        println!("cargo:rustc-link-arg={}",obj.display());
    }
    let mut files: Vec<_> = fs::read_dir(root.join("assets/ui"))
        .unwrap()
        .map(|f| f.unwrap().path())
        .collect();
    files.push(root.join("assets/logo.png"));
    files.sort();
    for f in files {
        let name = f.file_name().unwrap().to_str().unwrap();
        let url = if name == "logo.png" {
            "/logo.png".into()
        } else {
            format!("/ui/{name}")
        };
        let ty = match f.extension().and_then(|v| v.to_str()) {
            Some("html") => "text/html; charset=utf-8",
            Some("js") => "text/javascript; charset=utf-8",
            Some("css") => "text/css; charset=utf-8",
            Some("png") => "image/png",
            Some("svg") if name.starts_with("agent-") || name=="cc-scenery.svg" => "image/svg+xml",
            _ => continue,
        };
        index.push_str(&format!(
            "{url:?} => Some(({ty:?}, include_bytes!({f:?}).as_slice())),\n"
        ));
    }
    index.push_str("_ => None,\n}");
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("assets.rs"),
        index,
    )
    .unwrap();
}
