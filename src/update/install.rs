use super::release::{ARCHIVE, Release};
use anyhow::{Context, Result, ensure};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const WORK_FOLDER: &str = ".not-a-mic-update";
const PAYLOAD: &str = if cfg!(target_os = "macos") {
    "Not a Mic.app"
} else if cfg!(target_os = "windows") {
    "not-a-mic.exe"
} else {
    "not-a-mic"
};
const BUILD_FOLDERS: [&str; 2] = ["target", "dist"];

#[derive(Clone, Debug, PartialEq)]
pub struct Installation {
    target: PathBuf,
}

impl Installation {
    pub fn current() -> Option<Self> {
        Self::of(&std::env::current_exe().ok()?.canonicalize().ok()?)
    }

    fn of(program: &Path) -> Option<Self> {
        if program.iter().any(|part| BUILD_FOLDERS.iter().any(|folder| part == *folder)) {
            return None;
        }
        let target = if cfg!(target_os = "macos") {
            program.ancestors().find(|p| p.extension().is_some_and(|e| e == "app"))?
        } else {
            program
        };
        Some(Self { target: target.to_owned() })
    }

    pub fn install(&self, release: &Release) -> Result<()> {
        let work = self.work_folder()?;
        self.clean_up();
        fs::create_dir(&work)
            .with_context(|| format!("no permission to change {}", self.target.display()))?;
        let archive = work.join(ARCHIVE);
        let result = release.download(&archive).and_then(|()| self.replace(&work, &archive));
        self.clean_up();
        result
    }

    pub fn clean_up(&self) {
        if let Ok(work) = self.work_folder() {
            let _ = fs::remove_dir_all(work);
        }
    }

    pub fn start_after_exit(&self) -> Result<()> {
        if cfg!(windows) {
            Command::new(&self.target).spawn()?;
            return Ok(());
        }
        let start = if cfg!(target_os = "macos") { "open \"$1\"" } else { "exec \"$1\"" };
        let script = format!("while kill -0 \"$0\" 2>/dev/null; do sleep 0.2; done; {start}");
        let id = std::process::id().to_string();
        Command::new("/bin/sh").args(["-c", &script, &id]).arg(&self.target).spawn()?;
        Ok(())
    }

    fn work_folder(&self) -> Result<PathBuf> {
        Ok(self.target.parent().context("no parent folder")?.join(WORK_FOLDER))
    }

    fn replace(&self, work: &Path, archive: &Path) -> Result<()> {
        let unpacked = work.join("new");
        fs::create_dir(&unpacked)?;
        unpack(archive, &unpacked)?;
        let new = unpacked.join(PAYLOAD);
        ensure!(new.exists(), "the update is incomplete");
        if cfg!(target_os = "macos") {
            let check =
                Command::new("codesign").args(["--verify", "--strict"]).arg(&new).status()?;
            ensure!(check.success(), "the update has a broken signature");
        }
        let old = work.join("old");
        fs::rename(&self.target, &old)?;
        if let Err(e) = fs::rename(&new, &self.target) {
            fs::rename(&old, &self.target).context("cannot restore the old version")?;
            return Err(e.into());
        }
        Ok(())
    }
}

fn unpack(archive: &Path, folder: &Path) -> Result<()> {
    let status = if cfg!(target_os = "macos") {
        Command::new("ditto").args(["-x", "-k"]).arg(archive).arg(folder).status()?
    } else {
        system_command("tar").arg("-xf").arg(archive).arg("-C").arg(folder).status()?
    };
    ensure!(status.success(), "cannot unpack the update");
    Ok(())
}

#[cfg(windows)]
pub fn system_command(name: &str) -> Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let mut command = Command::new(Path::new(&root).join("System32").join(format!("{name}.exe")));
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

#[cfg(not(windows))]
pub fn system_command(name: &str) -> Command {
    Command::new(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn development_builds_are_left_alone() {
        assert_eq!(Installation::of(Path::new("/code/not-a-mic/target/release/not-a-mic")), None);
        let bundled = Path::new("/code/dist/Not a Mic.app/Contents/MacOS/not-a-mic");
        assert_eq!(Installation::of(bundled), None);
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn the_whole_app_is_replaced() {
        let program = Path::new("/Applications/Not a Mic.app/Contents/MacOS/not-a-mic");
        let app = Installation::of(program).unwrap();
        assert_eq!(app.target, Path::new("/Applications/Not a Mic.app"));
    }

    fn write_payload(path: &Path, text: &str) {
        if cfg!(target_os = "macos") {
            let contents = path.join("Contents");
            fs::create_dir_all(contents.join("Resources")).unwrap();
            fs::write(contents.join("Resources/text"), text).unwrap();
            let plist = "<plist version=\"1.0\"><dict><key>CFBundleIdentifier</key>\
                         <string>test</string></dict></plist>";
            fs::write(contents.join("Info.plist"), plist).unwrap();
            run(Command::new("codesign").args(["--force", "--sign", "-"]).arg(path));
        } else {
            fs::write(path, text).unwrap();
        }
    }

    fn read_payload(path: &Path) -> String {
        let text = if cfg!(target_os = "macos") { "Contents/Resources/text" } else { "" };
        let file = if text.is_empty() { path.to_owned() } else { path.join(text) };
        fs::read_to_string(file).unwrap()
    }

    fn pack(source: &Path, archive: &Path) {
        if cfg!(target_os = "macos") {
            let payload = source.join(PAYLOAD);
            run(Command::new("ditto").args(["-c", "-k", "--keepParent"]).arg(payload).arg(archive));
        } else {
            let mut tar = system_command("tar");
            run(tar.arg("-cf").arg(archive).arg("-C").arg(source).arg(PAYLOAD));
        }
    }

    fn run(command: &mut Command) {
        assert!(command.output().unwrap().status.success());
    }

    #[test]
    fn a_good_update_replaces_the_app_and_a_bad_one_changes_nothing() {
        let folder = std::env::temp_dir().join(format!("not-a-mic-swap-{}", std::process::id()));
        let (work, source) = (folder.join(WORK_FOLDER), folder.join("source"));
        fs::create_dir_all(&work).unwrap();
        fs::create_dir_all(&source).unwrap();
        let app = Installation { target: folder.join(PAYLOAD) };
        write_payload(&app.target, "old");
        let archive = work.join(ARCHIVE);

        fs::write(&archive, "not an archive").unwrap();
        assert!(app.replace(&work, &archive).is_err());
        assert_eq!(read_payload(&app.target), "old");
        fs::remove_dir_all(work.join("new")).unwrap();
        fs::remove_file(&archive).unwrap();

        write_payload(&source.join(PAYLOAD), "new");
        pack(&source, &archive);
        app.replace(&work, &archive).unwrap();
        assert_eq!(read_payload(&app.target), "new");
        app.clean_up();
        assert!(!work.exists());
        fs::remove_dir_all(folder).unwrap();
    }
}
