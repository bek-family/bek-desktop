//! What the person set, done.

use std::time::Instant;

use bek_protocol::bus::{Said, ShellProxy};
use bek_protocol::{Preferences, Theme};
use bek_services::icons::{Drawn, Icons};
use bek_services::installed::{self, Installed};
use bek_services::network::{Key, Network};
use bek_services::portal::{self, Dialog};
use bek_services::power::Light;
use bek_services::shortcuts::{self, Bound, Keys};
use bek_services::{Result, ServiceError, aside, cosmic, openers, programs, sound, store, themes};
use bek_surface::Head;
use bek_surface::words::{language_of, t};
use render::Bitmap;

use super::{News, TRIES, Window};
use crate::asked::{Asked, Preference};
use crate::pages::installed::ICON;

impl Window {
    /// `ask` done on a thread of its own; `failed` said, when it is not.
    fn aside(&self, failed: &'static str, ask: impl FnOnce() -> Result<()> + Send + 'static) {
        let post = self.post.clone();
        aside(failed, move || {
            if let Err(error) = ask() {
                log::warn!("{failed}: {error}");
                post.put(News::Said(failed));
            }
        });
    }

    pub(super) fn does(&mut self, asked: Asked) {
        match asked {
            Asked::Prefer(preference) => self.prefer(preference),
            Asked::PickWallpaper => self.pick_wallpaper(),
            Asked::Keyboard(keyboard) => {
                self.written(cosmic::write(cosmic::COMP, cosmic::Keyboard::KEY, &keyboard));
                self.page.change(|settings| settings.state.keyboard = keyboard);
                // The panel names the layouts.
                self.say_changed(Said::Preferences);
            }
            Asked::Pointing(key, device) => {
                self.written(cosmic::write(cosmic::COMP, key, &device));
                self.page.change(|settings| {
                    if key == cosmic::Pointing::MOUSE {
                        settings.state.mouse = device;
                    } else {
                        settings.state.touchpad = device;
                    }
                });
            }
            Asked::Tiling(on) => {
                self.written(themes::set_tiling(on));
                self.page.change(|settings| settings.state.tiling = on);
            }
            Asked::Heads(heads) => self.try_heads(&heads),
            Asked::KeepHeads(keep) => self.keep_heads(keep),
            Asked::Press(name) => self.wayland.take_all_keys(self.id, name.is_some()),
            Asked::ShortcutsBack => {
                self.keep_shortcuts(shortcuts::back(&self.page.app().state.shortcuts));
            }
            Asked::DropCommand(keys) => self.drop_command(&keys),
            Asked::Opener(name, program) => {
                let kinds = openers::KINDS.iter().find(|(own, _)| *own == name);
                self.written(kinds.map_or(Ok(()), |(_, kinds)| openers::choose(kinds, &program)));
                self.page.change(|_| ());
            }
            Asked::Installed => self.look_for_installed(),
            Asked::Weigh(key) => self.weigh(key),
            Asked::Uninstall(key) => self.uninstall(key),
            Asked::Store | Asked::Install(_) | Asked::Remove(_) => self.done_in_store(asked),
            asked => self.done_to_services(asked),
        }
    }

    fn written(&mut self, done: Result<()>) {
        if let Err(error) = done {
            log::error!("it is not kept: {error}");
            self.say("not-kept");
        }
    }

    fn say_changed(&self, said: Said) {
        if let Some(session) = self.services.session.clone() {
            aside("a change", move || {
                let told = ShellProxy::new(&session).and_then(|it| it.say_changed(said.name()));
                if let Err(error) = told {
                    log::info!("no shell to tell: {error}");
                }
            });
        }
    }

    fn prefer(&mut self, preference: Preference) {
        let changed = Preferences::change(|own| match preference {
            Preference::Dark(on) => own.theme = if on { Theme::Dark } else { Theme::Light },
            Preference::Accent(accent) => own.accent = accent,
            Preference::Text(percent) => own.text_percent = percent,
            Preference::Motion(on) => own.motion = on,
            Preference::OwnWallpaper => own.wallpaper = None,
            Preference::Language(language) => own.language = language,
            Preference::Corner(corner) => own.corner = corner,
            Preference::Quiet(on) => own.quiet = on,
            Preference::Seconds(on) => own.clock_seconds = on,
            Preference::Meters(on) => own.meters = on,
            Preference::Dock(dock) => own.dock = Some(dock),
            Preference::Clips(on) => own.clips = on,
            Preference::LockAfter(minutes) => own.lock.after_minutes = minutes,
            Preference::LockBeforeSleep(on) => own.lock.before_sleep = on,
            Preference::SleepAfter(minutes) => own.sleep_after_minutes = minutes,
            Preference::Allow(app, sense, on) => {
                own.allowed.entry(app).or_default().insert(sense, on);
            }
        });
        if let Err(error) = changed {
            log::error!("{error}");
            self.say("not-kept");
        }
        self.look_again();
        self.say_changed(Said::Preferences);
    }

    fn pick_wallpaper(&self) {
        let (Some(session), post) = (self.services.session.clone(), self.post.clone()) else {
            return;
        };
        let title = t("pick-wallpaper");
        aside("a picture", move || {
            let types = ["image/png", "image/jpeg", "image/webp"].map(str::to_owned).to_vec();
            let picked = portal::pick(&session, &title, &Dialog::Open { many: false, types });
            match picked.map(|files| files.into_iter().next()) {
                Ok(Some(path)) => {
                    let kept = Preferences::change(|own| own.wallpaper = Some(path));
                    if let Err(error) = kept {
                        log::error!("{error}");
                        return post.put(News::Said("not-kept"));
                    }
                    post.put(News::Preferences);
                    let shell = ShellProxy::new(&session);
                    // Without a shell there is nobody to paint it.
                    _ = shell.and_then(|it| it.say_changed(Said::Preferences.name()));
                }
                Ok(None) => {}
                Err(error) => {
                    log::error!("no picture can be picked: {error}");
                    post.put(News::Said("no-dialog"));
                }
            }
        });
    }

    fn try_heads(&mut self, heads: &[Head]) {
        let before = self.wayland.heads();
        if let Err(error) = self.wayland.set_heads(heads) {
            log::error!("{error}");
            return self.say("displays-failed");
        }
        self.before = Some((before, Instant::now() + TRIES));
        self.page.change(|settings| settings.draft = None);
    }

    /// The monitors kept as they are tried, or set as they were before.
    fn keep_heads(&mut self, keep: bool) {
        let before = self.before.take();
        self.page.change(|settings| settings.trying = None);
        if let Some((heads, _)) = before.filter(|_| !keep)
            && let Err(error) = self.wayland.set_heads(&heads)
        {
            log::error!("the monitors are not as they were: {error}");
        }
    }

    /// The person's `command` run by `keys` from now on.
    pub(super) fn keep_command(&mut self, command: &str, keys: Keys) {
        let custom = self.page.app().state.shortcuts.clone();
        self.keep_shortcuts(shortcuts::with_command(custom, command, keys));
    }

    fn drop_command(&mut self, keys: &Keys) {
        let mut custom = self.page.app().state.shortcuts.clone();
        custom.remove(keys);
        self.keep_shortcuts(custom);
    }

    pub(super) fn change_shortcut(&mut self, name: &str, keys: Keys) {
        let custom = self.page.app().state.shortcuts.clone();
        if let Some(shortcut) = shortcuts::all().iter().find(|it| it.name == name) {
            self.keep_shortcuts(shortcuts::changed(custom, shortcut, keys));
        }
    }

    fn keep_shortcuts(&mut self, custom: Bound) {
        self.written(shortcuts::keep(&custom));
        self.page.change(|settings| settings.state.shortcuts = custom);
    }

    /// What the person installed looked for, with its icons.
    fn look_for_installed(&self) {
        let post = self.post.clone();
        let language = language_of(&self.page.app().state.preferences.locale());
        let side = (ICON as f32 * self.wayland.scale(self.id)).ceil() as u32;
        aside("installed", move || {
            let all = installed::all(&programs::all(language));
            let mut icons = Icons::new();
            let icon = |it: &Installed| Some((it.key(), icons.get(&it.icon, side)?.clone()));
            let drawn = all.iter().filter_map(icon).collect();
            post.put(News::Installed(all, drawn));
        });
    }

    pub(super) fn show_installed(&mut self, all: Vec<Installed>, icons: Vec<(String, Drawn)>) {
        for (key, Drawn { width, height, rgba }) in icons {
            let Some(bitmap) = Bitmap::from_premultiplied(width, height, rgba) else {
                continue;
            };
            // Looked for again, it is there already.
            if let Some(number) = self.page.app().state.pictures.get(&key).copied() {
                self.page.pictures.replace(number, bitmap);
            } else {
                let number = self.page.pictures.insert(bitmap);
                self.page.change(|settings| settings.state.pictures.insert(key, number));
            }
        }
        self.page.change(|settings| settings.state.installed = Some(all));
    }

    fn installed_of(&self, key: &str) -> Option<Installed> {
        let all = self.page.app().state.installed.iter().flatten();
        all.into_iter().find(|installed| installed.key() == key).cloned()
    }

    fn weigh(&self, key: String) {
        if let Some(installed) = self.installed_of(&key) {
            let post = self.post.clone();
            aside("what goes with it", move || {
                post.put(News::GoesWith(key, installed::goes_with(&installed)));
            });
        }
    }

    fn uninstall(&mut self, key: String) {
        let Some(installed) = self.installed_of(&key) else {
            return;
        };
        self.page.change(|settings| settings.state.busy.push(key.clone()));
        let (post, session) = (self.post.clone(), self.services.session.clone());
        aside("a removal", move || {
            if let Err(error) = installed::remove(&installed) {
                log::error!("{key}: {error}");
                post.put(News::Said("remove-failed"));
            }
            if let Some(shell) = session.and_then(|session| ShellProxy::new(&session).ok()) {
                // Without a shell there is no list of programs to renew.
                _ = shell.say_changed(Said::Apps.name());
            }
            post.put(News::Uninstalled(key));
        });
    }

    fn done_in_store(&mut self, asked: Asked) {
        let post = self.post.clone();
        let language = language_of(&self.page.app().state.preferences.locale());
        let (name, install) = match asked {
            Asked::Install(name) => (name, true),
            Asked::Remove(name) => (name, false),
            _ => {
                self.page.change(|settings| settings.state.store_failed = false);
                return aside("the store", move || {
                    let offers = store::offers(language);
                    let offers = offers.map_err(|error| log::warn!("the store: {error}"));
                    post.put(News::Offers(offers.ok()));
                });
            }
        };
        let offers = self.page.app().state.offers.iter().flatten();
        let offer = offers.clone().find(|offer| offer.name == name).cloned();
        self.page.change(|settings| settings.state.busy.push(name.clone()));
        let session = self.services.session.clone();
        aside("the store", move || {
            let done = match offer.filter(|_| install) {
                Some(offer) => store::install(&offer),
                None => store::remove(&name),
            };
            if let Err(error) = done {
                log::error!("{name}: {error}");
                post.put(News::Said(if install { "install-failed" } else { "remove-failed" }));
            }
            if let Some(shell) = session.and_then(|session| ShellProxy::new(&session).ok()) {
                // Without a shell there is no list of programs to renew.
                _ = shell.say_changed(Said::Apps.name());
            }
            post.put(News::Settled(name));
        });
    }

    fn done_to_services(&mut self, asked: Asked) {
        match asked {
            Asked::Volume(side, percent) => {
                self.aside("sound-failed", move || sound::set_volume(side, percent));
            }
            Asked::Mute(side) => self.aside("sound-failed", move || sound::toggle_mute(side)),
            Asked::ChooseSound(side, name) => {
                self.aside("sound-failed", move || sound::choose(side, &name));
            }
            Asked::Light(percent) => {
                if let Some(power) = self.services.power.clone() {
                    self.aside("light-failed", move || power.set_light(Light::Screen, percent));
                }
                self.page.change(|settings| settings.state.light = Some(percent));
            }
            Asked::Profile(name) => {
                if let Some(power) = self.services.power.clone() {
                    let post = self.post.clone();
                    self.aside("mode-failed", move || {
                        power.set_profile(&name)?;
                        post.put(News::Power(power.battery(), power.profile()));
                        Ok(())
                    });
                }
            }
            asked => self.done_to_networks(asked),
        }
    }

    fn done_to_networks(&self, asked: Asked) {
        if let Some(bluez) = self.services.bluez.clone()
            && matches!(
                asked,
                Asked::Bluetooth(_)
                    | Asked::JoinDevice(_)
                    | Asked::LeaveDevice(_)
                    | Asked::ForgetDevice(_)
            )
        {
            return self.aside("bluetooth-failed", move || match asked {
                Asked::Bluetooth(on) => {
                    bluez.turn(on)?;
                    if on { bluez.look(true) } else { Ok(()) }
                }
                Asked::JoinDevice(device) => bluez.join(&device),
                Asked::LeaveDevice(device) => bluez.leave(&device),
                Asked::ForgetDevice(device) => bluez.forget(&device),
                _ => Ok(()),
            });
        }
        let Some(network) = self.services.network.clone() else {
            return;
        };
        if let Asked::Join(name, key) = asked {
            return self.join(network, name, key);
        }
        self.aside("network-failed", move || match asked {
            Asked::Wifi(on) => network.turn_wifi(on),
            Asked::Forget(name) => network.forget(&name),
            Asked::Look => {
                network.look();
                Ok(())
            }
            _ => Ok(()),
        });
    }

    fn join(&self, network: Network, name: String, key: Key) {
        let post = self.post.clone();
        aside("a network", move || match network.join(&name, &key) {
            Ok(()) => {}
            Err(ServiceError::WrongWord) => post.put(News::Refused(name)),
            Err(error) => {
                log::warn!("{name} is not joined: {error}");
                post.put(News::Said("network-failed"));
            }
        });
    }
}
