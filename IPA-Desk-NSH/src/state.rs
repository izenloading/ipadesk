//! What the window shows and the one task that may run at a time. Work happens
//! on blocking threads; signals are only written on the engine thread.
use crate::text::{Fix, Lang};
use ipa_desk_core::{
    self as core, App, Approval, Catalog, Device, Failure, Found, Job, Kind, Outcome, Package, Release, Stage,
};
use nsh_core::{element::desktop, prelude::*, storage::Storage};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

/// How many more releases one press reads.
pub const PAGE: usize = 10;
const CONFIGURATOR: &str = "https://apps.apple.com/app/id1037126344";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Task {
    Account,
    Search,
    Releases,
    More,
    Rest,
    Find,
    Devices,
    Import,
    Download,
    Prepare,
    Install,
}

#[derive(Clone, PartialEq)]
pub enum Notice {
    /// What went wrong, and what trying again runs.
    Problem(Failure, Task),
    Downloaded(PathBuf, Package),
    Installed(String, String),
    /// The window was asked to close while the phone is installing.
    Wait,
}

#[derive(Clone, Default, PartialEq)]
pub enum Account {
    #[default]
    Unknown,
    In(String),
}

/// What will be installed: a release of the store, or a file the user has.
#[derive(Clone, PartialEq)]
pub enum Target {
    Release(App, Release),
    File(PathBuf, Package),
}

#[derive(Clone, Copy)]
pub struct Ui {
    pub lang: Signal<Lang>,
    pub account: Signal<Account>,
    pub query: Signal<String>,
    pub results: Signal<Vec<App>>,
    pub app: Signal<Option<App>>,
    pub ids: Signal<Vec<u64>>,
    /// The releases with known details, highest external ID first.
    pub releases: Signal<Vec<Release>>,
    pub unread: Signal<usize>,
    pub wanted: Signal<String>,
    /// The version last looked for and what came of it.
    pub found: Signal<Option<(String, Found)>>,
    pub target: Signal<Option<Target>>,
    pub devices: Signal<Vec<Device>>,
    pub device: Signal<Option<Device>>,
    pub folder: Signal<PathBuf>,
    /// The package of the last download or check, to show in Finder.
    pub file: Signal<Option<PathBuf>>,
    pub approval: Signal<Option<Approval>>,
    pub notice: Signal<Option<Notice>>,
    pub task: Signal<Option<Task>>,
    pub stage: Signal<Stage>,
    pub seconds: Signal<u64>,
    leaving: Signal<bool>,
    /// The app itself. Work belongs to it, not to the button that started it:
    /// a notice goes away when its button is pressed, and would take it along.
    owner: Owner,
    job: Stored<Job>,
    catalog: Stored<Arc<Mutex<Catalog>>>,
    data: Stored<PathBuf>,
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

/// The path of a `file:` URL.
pub fn file_of(uri: &str) -> Option<PathBuf> {
    let path = uri.strip_prefix("file://")?;
    let path = path.strip_prefix("localhost").unwrap_or(path);
    let mut bytes = Vec::with_capacity(path.len());
    let mut rest = path.bytes();
    while let Some(b) = rest.next() {
        let digit = |b: Option<u8>| (b? as char).to_digit(16);
        bytes.push(if b == b'%' { (digit(rest.next())? * 16 + digit(rest.next())?) as u8 } else { b });
    }
    Some(PathBuf::from(String::from_utf8(bytes).ok()?)).filter(|p| p.is_absolute())
}

impl Ui {
    pub fn new() -> Self {
        let lang = Storage::get_item("language").and_then(|code| Lang::from_code(&code));
        let folder = Storage::get_item("folder").map(PathBuf::from).filter(|p| p.is_absolute());
        let data = data_dir().unwrap_or_else(|| std::env::temp_dir().join("ipa-desk"));
        Self {
            lang: signal(lang.unwrap_or_else(|| Lang::of_locale(locale().as_str()))),
            account: signal(Account::Unknown),
            query: signal(String::new()),
            results: signal(Vec::new()),
            app: signal(None),
            ids: signal(Vec::new()),
            releases: signal(Vec::new()),
            unread: signal(0),
            wanted: signal(String::new()),
            found: signal(None),
            target: signal(None),
            devices: signal(Vec::new()),
            device: signal(None),
            folder: signal(folder.unwrap_or_else(|| home().join("Downloads/IPA Desk"))),
            file: signal(None),
            approval: signal(None),
            notice: signal(None),
            task: signal(None),
            stage: signal(Stage::Working),
            seconds: signal(0),
            leaving: signal(false),
            owner: Owner::current(),
            job: stored(Job::default()),
            catalog: stored(Arc::new(Mutex::new(Catalog::open(&data)))),
            data: stored(data),
        }
    }

    pub fn say(self, chinese: &'static str, english: &'static str) -> &'static str {
        self.lang.get().pick(chinese, english)
    }

    /// Whether a task runs. In a view this follows it; in a handler it asks once.
    pub fn busy(self) -> bool {
        self.task.with(Option::is_some)
    }

    pub fn set_language(self, lang: Lang) {
        self.lang.set(lang);
        let _ = Storage::set_item("language", lang.code());
    }

    fn spawn(self, work: impl Future<Output = ()> + 'static) {
        drop(self.owner.run(|| spawn(work)));
    }

    /// Runs `work` off the engine thread as the only task. `done` gets what it
    /// made; a failure becomes a notice that offers `task` again.
    fn run<T: Send + 'static>(
        self,
        task: Task,
        work: impl FnOnce(&Job) -> Outcome<T> + Send + 'static,
        done: impl FnOnce(T) + 'static,
    ) {
        if self.task.with_untracked(Option::is_some) {
            return;
        }
        let job = Job::default();
        self.job.with(|slot| *slot = job.clone());
        self.notice.set(None);
        self.approval.set(None);
        self.stage.set(Stage::Working);
        self.seconds.set(0);
        self.task.set(Some(task));
        let started = Instant::now();
        let watched = job.clone();
        let watch = self.owner.run(|| {
            set_interval(Duration::from_millis(250), move || {
                self.stage.set(watched.stage());
                self.seconds.set(started.elapsed().as_secs());
            })
        });
        self.spawn(async move {
            let outcome = blocking(move || work(&job)).await;
            watch.cancel();
            self.task.set(None);
            if self.leaving.get_untracked() {
                desktop::quit();
                return;
            }
            match outcome.unwrap_or_else(|_| Err(Kind::DeviceOther.into())) {
                Ok(value) => done(value),
                Err(failure) => self.fail(failure, task),
            }
        });
    }

    fn fail(self, failure: Failure, task: Task) {
        if failure.kind == Kind::NotSignedIn {
            self.account.set(Account::Unknown);
        }
        // An installation is never simply sent again: check first.
        let task = if task == Task::Install { Task::Prepare } else { task };
        self.notice.set(Some(Notice::Problem(failure, task)));
    }

    /// Runs `task` with what the window holds now.
    pub fn start(self, task: Task) {
        match task {
            Task::Account => self.check_account(),
            Task::Search => self.search(),
            Task::Releases => self.list_releases(),
            Task::More => self.read_more(PAGE),
            Task::Rest => self.read_more(usize::MAX),
            Task::Find => self.find(),
            Task::Devices => self.find_devices(false),
            Task::Import => self.import(),
            Task::Download => self.download(),
            Task::Prepare => self.prepare(),
            Task::Install => self.install(),
        }
    }

    pub fn stop(self) {
        self.job.with(|job| job.cancel());
    }

    /// The window's close button and Quit: never in the middle of an install.
    pub fn leave(self) {
        match self.task.get_untracked() {
            None => desktop::quit(),
            Some(Task::Install) => self.notice.set(Some(Notice::Wait)),
            Some(_) => {
                self.leaving.set(true);
                self.stop();
            }
        }
    }

    fn check_account(self) {
        self.run(Task::Account, core::account, move |name| self.account.set(Account::In(name)));
    }

    fn search(self) {
        let text = self.query.get_untracked();
        let tag = locale().as_str().to_owned();
        let region = tag.rsplit('-').next().unwrap_or_default().to_owned();
        self.run(
            Task::Search,
            move |job| core::search(&text, &region, job),
            move |apps| {
                // One app, from a link or an ID, needs no choosing.
                let only = (apps.len() == 1).then(|| apps[0].clone());
                self.results.set(apps);
                if let Some(app) = only {
                    self.choose_app(app);
                }
            },
        );
    }

    pub fn choose_app(self, app: App) {
        if self.busy() {
            return;
        }
        self.app.set(Some(app));
        self.target.set(None);
        self.approval.set(None);
        self.ids.set(Vec::new());
        self.releases.set(Vec::new());
        self.unread.set(0);
        self.found.set(None);
        self.wanted.set(String::new());
        self.list_releases();
    }

    /// Shows what the catalog knows of the chosen app.
    fn refresh(self) {
        let Some(app) = self.app.get_untracked() else { return };
        let ids = self.ids.get_untracked();
        self.catalog.with(|catalog| {
            let catalog = catalog.lock().unwrap_or_else(|e| e.into_inner());
            self.releases.set(ids.iter().filter_map(|id| catalog.known(app.id, *id).cloned()).collect());
            self.unread.set(ids.iter().filter(|id| !catalog.settled(app.id, **id)).count());
            if let Some((wanted, _)) = self.found.get_untracked() {
                let found = catalog.matches(app.id, &ids, &wanted);
                self.found.set(Some((wanted, found)));
            }
        });
    }

    fn list_releases(self) {
        let Some(app) = self.app.get_untracked() else { return };
        self.run(
            Task::Releases,
            move |job| core::releases(app.id, job),
            move |ids| {
                self.ids.set(ids);
                self.refresh();
                if self.releases.with_untracked(|r| r.len() < PAGE) && self.unread.get_untracked() > 0 {
                    self.read_more(PAGE);
                }
            },
        );
    }

    /// Runs `work` on the catalog. What it learned shows even when it stopped.
    fn with_catalog<T: Send + 'static>(
        self,
        task: Task,
        work: impl FnOnce(&mut Catalog, u64, &[u64], &Job) -> Outcome<T> + Send + 'static,
        done: impl FnOnce(T) + 'static,
    ) {
        let Some(app) = self.app.get_untracked() else { return };
        let ids = self.ids.get_untracked();
        let catalog = self.catalog.with(|c| c.clone());
        self.run(
            task,
            move |job| {
                let mut catalog = catalog.lock().unwrap_or_else(|e| e.into_inner());
                Ok(work(&mut catalog, app.id, &ids, job))
            },
            move |outcome| {
                self.refresh();
                match outcome {
                    Ok(value) => done(value),
                    Err(failure) => self.fail(failure, task),
                }
            },
        );
    }

    fn read_more(self, count: usize) {
        let task = if count == usize::MAX { Task::Rest } else { Task::More };
        self.with_catalog(task, move |catalog, app, ids, job| catalog.read(app, ids, count, job), |()| {});
    }

    /// Looks for the typed version, or takes the typed external version ID.
    fn find(self) {
        let wanted = self.wanted.get_untracked().trim().to_owned();
        if wanted.is_empty() {
            self.found.set(None);
            return;
        }
        if self.busy() {
            return;
        }
        // What was chosen before is not what is being looked for now.
        self.target.set(None);
        if wanted.len() >= 6
            && let Ok(external) = wanted.parse::<u64>()
        {
            self.with_catalog(
                Task::Find,
                move |catalog, app, _, job| catalog.release(app, external, job),
                move |release| {
                    self.found.set(None);
                    self.ids.update(|ids| {
                        if !ids.contains(&release.external) {
                            ids.push(release.external);
                            ids.sort_unstable_by(|a, b| b.cmp(a));
                        }
                    });
                    self.refresh();
                    self.choose_release(release);
                },
            );
            return;
        }
        let looked = wanted.clone();
        self.with_catalog(
            Task::Find,
            move |catalog, app, ids, job| catalog.find(app, ids, &looked, job),
            move |found| {
                if let [only] = found.matches.as_slice() {
                    self.choose_release(only.clone());
                }
                self.found.set(Some((wanted, found)));
            },
        );
    }

    pub fn show_all(self) {
        self.wanted.set(String::new());
        self.found.set(None);
    }

    pub fn choose_release(self, release: Release) {
        if self.busy() {
            return;
        }
        let Some(app) = self.app.get_untracked() else { return };
        self.approval.set(None);
        self.notice.set(None);
        self.target.set(Some(Target::Release(app, release)));
    }

    /// Picks a file the user already has.
    fn import(self) {
        if self.busy() {
            return;
        }
        self.spawn(async move {
            let picked = file_dialog()
                .button_label(self.lang.get_untracked().pick("选择", "Choose"))
                .filter(nsh_core::file_dialog::FileFilter::new("IPA", ["ipa"]))
                .open_file()
                .await;
            if let Ok(Some(file)) = picked {
                self.open_file(file);
            }
        });
    }

    pub fn open_file(self, file: PathBuf) {
        let path = file.clone();
        self.file.set(Some(file.clone()));
        self.run(
            Task::Import,
            move |_| Package::read(&path),
            move |package| self.target.set(Some(Target::File(file, package))),
        );
    }

    pub fn choose_folder(self) {
        self.spawn(async move {
            let label = self.lang.get_untracked().pick("保存到这里", "Save Here");
            if let Ok(Some(folder)) = file_dialog().button_label(label).open_folder().await {
                let _ = Storage::set_item("folder", folder.to_string_lossy());
                self.folder.set(folder);
            }
        });
    }

    fn find_devices(self, then_prepare: bool) {
        // A locked phone does not hide the ones that can be used.
        let work = |job: &Job| {
            let mut ready = Vec::new();
            let mut problem = None;
            for (_, device) in core::devices(job)? {
                match device {
                    Ok(device) => ready.push(device),
                    Err(failure) => problem = Some(failure),
                }
            }
            match problem {
                Some(failure) if ready.is_empty() => Err(failure),
                _ => Ok(ready),
            }
        };
        if self.busy() {
            return;
        }
        self.devices.set(Vec::new());
        // Trying again goes on with what the device was needed for.
        let task = if then_prepare { Task::Prepare } else { Task::Devices };
        self.run(task, work, move |ready| {
            let chosen = self.device.get_untracked();
            let same = chosen.and_then(|c| ready.iter().find(|d| d.udid == c.udid).cloned());
            let device = same.or_else(|| (ready.len() == 1).then(|| ready[0].clone()));
            self.devices.set(ready);
            self.device.set(device.clone());
            if then_prepare {
                match device {
                    Some(_) => self.prepare(),
                    None => self.fail(Kind::SeveralDevices.into(), Task::Prepare),
                }
            }
        });
    }

    pub fn choose_device(self, device: Device) {
        if !self.busy() {
            self.approval.set(None);
            self.device.set(Some(device));
        }
    }

    fn download(self) {
        let Some(Target::Release(app, release)) = self.target.get_untracked() else { return };
        let folder = self.folder.get_untracked();
        self.file.set(Some(core::destination(&app, &release, &folder)));
        self.run(
            Task::Download,
            move |job| core::download(&app, &release, &folder, job),
            move |(file, package)| self.notice.set(Some(Notice::Downloaded(file, package))),
        );
    }

    /// Everything up to the user's agreement: a device, the package, the check.
    fn prepare(self) {
        let Some(target) = self.target.get_untracked() else { return };
        let Some(device) = self.device.get_untracked() else {
            self.find_devices(true);
            return;
        };
        let folder = self.folder.get_untracked();
        self.file.set(Some(match &target {
            Target::File(file, _) => file.clone(),
            Target::Release(app, release) => core::destination(app, release, &folder),
        }));
        self.run(
            Task::Prepare,
            move |job| {
                let file = match target {
                    Target::File(file, _) => file,
                    Target::Release(app, release) => core::download(&app, &release, &folder, job)?.0,
                };
                Ok(core::prepare(&file, &device, job))
            },
            move |outcome| match outcome {
                Ok(approval) => self.approval.set(Some(approval)),
                Err(failure) => {
                    // Look for the device again next time.
                    if matches!(failure.kind, Kind::NoDevice | Kind::DeviceChanged) {
                        self.device.set(None);
                        self.devices.set(Vec::new());
                    }
                    self.fail(failure, Task::Prepare);
                }
            },
        );
    }

    fn install(self) {
        let Some(approval) = self.approval.get_untracked() else { return };
        let name = approval.package.name.clone();
        self.run(
            Task::Install,
            move |job| approval.install(job),
            move |(version, _)| self.notice.set(Some(Notice::Installed(name, version))),
        );
    }

    pub fn fix(self, fix: Fix) {
        match fix {
            Fix::SignIn => {
                let chinese = self.lang.get_untracked() == Lang::Chinese;
                match core::sign_in_script(&self.data.with(|d| d.clone()), chinese) {
                    Ok(script) => drop(open_path(script)),
                    Err(failure) => self.fail(failure, Task::Account),
                }
            }
            Fix::StorePage => {
                let id = match self.target.get_untracked() {
                    Some(Target::Release(app, _)) => Some(app.id),
                    _ => self.app.with_untracked(|app| app.as_ref().map(|a| a.id)),
                };
                if let Some(id) = id {
                    drop(open_url(format!("https://apps.apple.com/app/id{id}")));
                }
            }
            Fix::ShowFile => {
                if let Some(file) = self.file.get_untracked() {
                    drop(reveal_path(file));
                }
            }
            Fix::Configurator => drop(open_url(CONFIGURATOR)),
            Fix::ChooseFolder => self.choose_folder(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropped_files_have_their_real_path() {
        assert_eq!(file_of("file:///a%20b/%E4%B8%8B.ipa"), Some("/a b/下.ipa".into()));
        assert_eq!(file_of("https://example.com/a.ipa"), None);
        assert_eq!(file_of("file:///a%2"), None);
    }
}
