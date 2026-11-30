//! Removes a user-local install using the manifest written by `install.sh`.
//! Package-manager installs are removed by the package manager instead.

use std::path::{Path, PathBuf};

fn manifest() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let prefix = exe.parent()?.parent()?;
    let path = prefix.join("lib/prism-type/install-manifest");
    path.is_file().then_some(path)
}

pub fn run(purge: bool, yes: bool) {
    let Some(manifest) = manifest() else {
        println!("No user-local install found next to this binary.");
        println!("If you installed a package, remove it with your package manager:");
        println!("  Arch/Artix: sudo pacman -R prism-type");
        println!("  NixOS:      remove prism-type from your configuration and rebuild");
        println!("Settings, learned words, and models are removed with: prism-type purge");
        return;
    };
    let text = std::fs::read_to_string(&manifest).unwrap_or_default();
    let files: Vec<&str> = text.lines().filter(|l| l.starts_with('/')).collect();
    println!(
        "This removes {} installed files listed in {}",
        files.len(),
        manifest.display()
    );
    if !super::confirm("Continue?", yes) {
        return;
    }
    if let Some(mut s) = prism_ipc::connect_existing() {
        let _ = prism_ipc::send(&mut s, &prism_ipc::Request::Shutdown);
    }
    for file in &files {
        match std::fs::remove_file(file) {
            Ok(()) => println!("removed {file}"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => eprintln!("{file}: {e}"),
        }
    }
    let _ = std::fs::remove_file(&manifest);
    if let Some(dir) = manifest.parent() {
        let _ = std::fs::remove_dir(dir);
    }
    for file in &files {
        remove_empty_parents(Path::new(file));
    }
    println!("Restart fcitx5 (or log out) to unload the addon.");
    if purge {
        super::purge(yes);
    } else {
        println!("Your settings and models are kept. Remove them with: prism-type purge");
    }
}

/// Removes the app's own empty directories, never shared ones like `bin`.
fn remove_empty_parents(file: &Path) {
    let mut dir = file.parent();
    while let Some(d) = dir {
        let name = d.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if !name.contains("prism-type") || std::fs::remove_dir(d).is_err() {
            break;
        }
        dir = d.parent();
    }
}
