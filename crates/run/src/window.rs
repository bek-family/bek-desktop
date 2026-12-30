//! The app's window: the app run as a phone runs it, its page drawn as it
//! changes and a person sees it, and nothing done while nothing happens.

mod asks;
mod events;

use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use apphost::{App, AppError, Cameras, Engine, Network, Setup};
use bek_protocol::{Preferences, Sense, folders};
use bek_surface::look::{Look, fonts};
use bek_surface::words::language_of;
use bek_surface::{Loop, PageView, Parts, Reader, SurfaceId, Wayland, Widgets, WindowPlace};
use render::Fonts;

use crate::answers::Reach;
use crate::cover::{Cover, Press, Why, speak_in};
use crate::inbox::{Message, Post};
use crate::instance::Instance;
use crate::media::{self, Media};
use crate::options::Options;
use crate::package::{Package, is_made_wide};
use crate::remembered::{self, LEAST, Stood};

/// How long after a frame that is not shown the window is one nobody sees.
const UNSEEN: Duration = Duration::from_millis(600);
/// How many times over a page is drawn again at once for what its app does
/// as it is told what shows of it.
const SHOWINGS: usize = 8;

/// The app running, and its page as the window has it.
struct Running {
    app: App,
    view: PageView,
}

/// An app's window.
pub struct Window {
    loops: Loop,
    wayland: Wayland,
    id: SurfaceId,
    package: Package,
    engine: Option<Engine>,
    preferences: Preferences,
    look: Look,
    fonts: Fonts,
    made_wide: bool,
    running: Option<Running>,
    /// What is over its page, or in its place.
    cover: Option<Widgets<Cover>>,
    reach: Reach,
    media: Media,
    reader: Reader,
    post: Post,
    inbox: Receiver<Message>,
    /// When the frame shown last was; none once the compositor said it was
    /// its turn for the next.
    shown_at: Option<Instant>,
    /// What is on the clipboard of the app's that is a secret, until then.
    secret_until: Option<Instant>,
    /// What the app asked to be opened, until there is leave for it.
    opens: Option<asks::Opens>,
    /// When it was begun, until its page is first shown.
    began: Option<Instant>,
    done: bool,
}

/// The engine apps are run by, what it compiled kept for the next time.
///
/// # Errors
///
/// When it cannot be made.
pub fn engine() -> Result<Engine, AppError> {
    let cache = folders::cache().join("compiled");
    if let Err(error) = std::fs::create_dir_all(&cache) {
        log::warn!("{}: {error}", cache.display());
        return apphost::engine(None);
    }
    apphost::engine(Some(&cache))
}

/// What the app is started with on this computer.
pub fn setup(package: &Package, preferences: &Preferences, network: Network) -> Setup {
    let manifest = &package.manifest;
    let needs = |need: &str| manifest.needs(need);
    let shared = needs("files").then(folders::link_shared);
    let shared = shared.transpose().unwrap_or_else(|error| {
        log::error!("the person's folders are not there for it: {error}");
        None
    });
    let allows = |sense: Sense| preferences.allows(&manifest.name, sense) != Some(false);
    let films = needs("camera") && allows(Sense::Camera);
    Setup {
        data: folders::data_of(&manifest.name),
        context: crate::phone::context(preferences),
        needs: manifest.needs.clone(),
        alarm: apphost::AlarmState::default(),
        woken: false,
        network,
        origins: manifest.network.clone(),
        shared,
        films: Some(media::opener()),
        cameras: if films { media::cameras() } else { Cameras::default() },
        microphone: needs("microphone") && allows(Sense::Microphone),
        own_files: None,
        picker: true,
        wallpaper: true,
        // The compositor has no way to leave a window out of a picture.
        secrecy: false,
    }
}

impl Window {
    /// The window of `package`'s app opened, the app not begun yet.
    pub fn open(
        (loops, mut wayland): (Loop, Wayland),
        package: Package,
        (post, inbox): (Post, Receiver<Message>),
        instance: Option<&Instance>,
    ) -> Self {
        let name = &package.manifest.name;
        let preferences = Preferences::read();
        let look = Look::of(&preferences);
        let language = language_of(&preferences.locale());
        speak_in(language);
        let Stood { size, maximized } = remembered::stood(name);
        let id = wayland.open_window(&WindowPlace {
            app: bek_protocol::bus::app_id(name),
            title: package.manifest.title(language).to_owned(),
            size,
            least: LEAST,
            maximized,
        });
        let reach = Reach::new(name, instance, &post);
        let title = package.manifest.title(language).to_owned();
        Self {
            made_wide: is_made_wide(&package.component),
            fonts: fonts(look),
            media: Media::new(post.clone()),
            reader: Reader::new(&title, &loops.waker()),
            loops,
            wayland,
            id,
            package,
            engine: None,
            preferences,
            look,
            running: None,
            cover: None,
            reach,
            post,
            inbox,
            shown_at: None,
            secret_until: None,
            opens: None,
            began: Some(Instant::now()),
            done: false,
        }
    }

    /// The app begun, and its window kept until it is closed.
    ///
    /// # Errors
    ///
    /// When the compositor is gone.
    pub fn run(mut self, options: Options) -> Result<(), Box<dyn std::error::Error>> {
        self.engine = Some(engine()?);
        self.begin();
        if let Some(began) = self.began {
            log::info!("begun in {} ms", began.elapsed().as_millis());
        }
        if let Some(argument) = options.argument {
            self.post.put(Message::Argument(argument));
        }
        if options.shared != bek_protocol::bus::Shared::default() {
            self.post.put(Message::Shared(options.shared));
        }
        if let Ok(token) = std::env::var("XDG_ACTIVATION_TOKEN") {
            self.wayland.activate(self.id, token);
        }
        while !self.done {
            let until = self.next_wake();
            for event in self.loops.wait(&mut self.wayland, until)? {
                self.happened(&event);
            }
            while let Ok(message) = self.inbox.try_recv() {
                self.came(message);
            }
            self.go_on();
            self.draw();
        }
        self.keep_size();
        apphost::flush_stores();
        Ok(())
    }

    /// The app started, or started again.
    fn begin(&mut self) {
        (self.running, self.cover) = (None, None);
        let waker = self.post.waker();
        let network = Network::new(&[], false, Arc::new(move || waker.wake()));
        let setup = setup(&self.package, &self.preferences, network);
        let begun =
            self.engine.as_ref().map(|engine| App::start(engine, &self.package.component, setup));
        match begun {
            Some(Ok(mut app)) => {
                app.offer_films(true);
                self.reach.tell(&mut app);
                let shows = self.look.window(self.made_wide);
                let view = PageView::new(app.page().0, shows, Instant::now());
                self.running = Some(Running { app, view });
                self.resize();
                self.update();
                self.ask_place();
            }
            Some(Err(error)) => self.stopped(&error),
            None => {}
        }
    }

    /// The app ended by itself: why is shown in its place.
    fn stopped(&mut self, error: &AppError) {
        log::error!("{}: {error}", self.package.manifest.name);
        self.running = None;
        self.cover_with(Why::Stopped(error.to_string()));
    }

    fn cover_with(&mut self, why: Why) {
        let language = language_of(&self.preferences.locale());
        let title = self.package.manifest.title(language).to_owned();
        let cover = Cover { title, why, pressed: None };
        self.cover = Some(Widgets::new(cover, self.look.window(false)));
        self.resize();
    }

    /// What is on the window as large as the window is.
    fn resize(&mut self) {
        let (Some(size), scale) = (self.wayland.pixels(self.id), self.wayland.scale(self.id))
        else {
            return;
        };
        if let Some(running) = &mut self.running {
            running.view.resize(size, scale);
        }
        if let Some(cover) = &mut self.cover {
            cover.resize(size, scale);
        }
    }

    /// Whether nobody sees the window: another is over it, it is on another
    /// workspace, or put away. The compositor then asks for no more frames.
    fn is_unseen(&self) -> bool {
        self.shown_at.is_some_and(|at| at.elapsed() > UNSEEN)
    }

    fn next_wake(&self) -> Option<Instant> {
        let now = Instant::now();
        let mut wakes = vec![self.secret_until];
        if let Some(Running { app, view }) = &self.running {
            wakes.push(self.media.next_wake());
            if !self.is_unseen() {
                wakes.extend([app.next_frame(), app.pictures_move_at()]);
                wakes.push(self.wayland.paced(self.id, view.next_wake()));
                wakes.push(app.draws_pictures().then(|| now + Duration::from_millis(2)));
                // A frame waited for that does not come is of a window unseen.
                wakes.push(self.shown_at.map(|at| at + UNSEEN + Duration::from_millis(1)));
            } else if self.media.is_heard() || app.is_calling() {
                wakes.push(app.next_frame());
            }
        }
        if let Some(cover) = &self.cover {
            wakes.push(self.wayland.paced(self.id, cover.next_wake()));
        }
        wakes.into_iter().flatten().min()
    }

    /// What is due done: the app updated, what moves moved.
    fn go_on(&mut self) {
        let now = Instant::now();
        self.read_by_ear();
        if self.secret_until.is_some_and(|until| until <= now) {
            self.secret_until = None;
            self.wayland.forget_copied();
        }
        if let Some(cover) = &mut self.cover {
            cover.go_on(&mut self.fonts);
            if let Some(press) = cover.app().pressed {
                return self.answered(press);
            }
        }
        let unseen = self.is_unseen();
        let Some(Running { app, view }) = &mut self.running else {
            return;
        };
        let heard = self.media.go_on(app);
        if !unseen {
            let (document, images) = app.page();
            view.go_on(&mut Parts { document, images, fonts: &mut self.fonts }, now);
            if app.move_pictures(now) || heard {
                view.invalidate();
            }
        }
        // Unseen, it is run only for what comes to it, as on a phone.
        let goes = !unseen || app.has_heard() || app.is_calling() || self.media.is_heard();
        if goes && app.wants_update(now) {
            self.update();
        }
    }

    /// What a screen reader did, or asked to be told.
    fn read_by_ear(&mut self) {
        let asked = self.reader.wants();
        for act in self.reader.take_acts() {
            if let Some(cover) = &mut self.cover {
                cover.act(&mut self.fonts, act);
            } else if let Some(Running { app, view }) = &mut self.running {
                let (document, images) = app.page();
                view.act(&mut Parts { document, images, fonts: &mut self.fonts }, act);
            }
        }
        if let Some(Running { app, view }) = self.running.as_mut().filter(|_| asked) {
            self.reader.read(app.page().0, view.viewport());
        }
    }

    /// The app updated, and what it asked for done.
    fn update(&mut self) {
        let Some(Running { app, .. }) = &mut self.running else {
            return;
        };
        self.media.tell(app);
        if let Err(error) = app.update() {
            return self.stopped(&error);
        }
        self.answer();
    }

    /// The page drawn, when it is to be and the compositor is ready for it.
    fn draw(&mut self) {
        let now = Instant::now();
        if !self.wayland.is_ready(self.id) {
            return;
        }
        if self.cover.is_some() {
            return self.draw_cover();
        }
        for _ in 0..SHOWINGS {
            let Some(Running { app, view }) = &mut self.running else {
                return;
            };
            let (document, images) = app.page();
            if !view.wants_drawing(document, now) {
                return;
            }
            let mut parts = Parts { document, images, fonts: &mut self.fonts };
            let change = view.draw(&mut parts, now);
            let caret = view.caret(&mut parts);
            let told = app.page().0.has_events();
            app.saw_pictures(view.pictures());
            if let (Some(change), Some(canvas)) = (change, view.canvas()) {
                self.wayland.show(self.id, canvas, &change);
                self.shown_at = Some(now);
                if let Some(began) = self.began.take() {
                    log::info!("shown in {} ms", began.elapsed().as_millis());
                }
            }
            self.wayland.set_typing(caret.map(|caret| caret.0), caret.is_some_and(|caret| caret.1));
            self.reader.read(app.page().0, view.viewport());
            if !told {
                return;
            }
            // What it was told of as it shows is answered in the next frame.
            self.update();
            if !self.wayland.is_ready(self.id) {
                return;
            }
        }
    }

    fn draw_cover(&mut self) {
        let Some(cover) = self.cover.as_mut().filter(|cover| cover.wants_drawing()) else {
            return;
        };
        let change = cover.draw(&mut self.fonts);
        self.reader.read(cover.document(), cover.view().viewport());
        if let (Some(change), Some(canvas)) = (change, cover.view().canvas()) {
            self.wayland.show(self.id, canvas, &change);
            self.shown_at = Some(Instant::now());
        }
    }

    /// What was pressed on what is over the page.
    fn answered(&mut self, press: Press) {
        let why = self.cover.take().map(|cover| cover.app().why.clone());
        match (press, why) {
            (Press::Allow(allowed), Some(Why::Asks(sense))) => self.allow(sense, allowed),
            _ => self.begin(),
        }
        if let Some(running) = &mut self.running {
            running.view.invalidate();
        }
    }

    fn keep_size(&self) {
        if let Some(size) = self.wayland.size(self.id) {
            let maximized =
                self.wayland.is_maximized(self.id) || self.wayland.is_fullscreen(self.id);
            remembered::keep(&self.package.manifest.name, Stood { size, maximized });
        }
    }
}
