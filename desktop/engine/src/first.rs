//! What is asked at the first start: what was found on this computer for it, and a pack to begin with for somebody who has none.

use std::sync::Arc;

use gpui::{App, Context, Entity, SharedString};
use moru_first::data::{Act, Here, Offered, Popular, Source};
use moru_frame::Desk;
use moru_launcher::{
    self as launcher, CancellationToken, Error, Instance, Launcher, Official, Project, Release,
    Version,
};
use moru_web_client::WebClient;

use crate::{
    Ask, Changed, Engine, Shows,
    browse::best,
    connect,
    home::art,
    pack::language_name,
    shared::{self, Meant, Offer},
    workbench::has_translated,
};

pub fn first(engine: &Entity<Engine>, cx: &mut App) -> Entity<Desk<dyn Source>> {
    let of = &[
        Changed::Packs,
        Changed::Elsewhere,
        Changed::Projects,
        Changed::Pictures,
        Changed::Translating,
        Changed::Settings,
    ];
    let asked = engine.read(cx);
    // Nobody else is asked, and needs to have his disk looked at for it.
    let is_new = asked.settings.now().side.is_none();
    let has_translated = is_new && has_translated(&asked.launcher);
    let has_official = is_new && Official::find().is_some();
    let here = move |engine: &Engine, cx: &App| here(engine, has_translated, has_official, cx);
    connect::<dyn Source, _>(engine, cx, of, here, |shows, ask| {
        Box::new(First { shows, ask })
    })
}

struct First {
    shows: Shows<Here>,
    ask: Ask,
}

impl Source for First {
    fn here(&self) -> Arc<Here> {
        self.shows.now()
    }

    fn act(&mut self, act: Act) -> Option<SharedString> {
        self.ask.of(move |engine, cx| match act {
            Act::Answer(side) => engine
                .settings
                .change(|settings| settings.side = Some(side)),
            Act::Count(ids) => {
                // The one asked for last comes first.
                for id in ids.iter().rev() {
                    if engine.tally(id).is_none() && !engine.is_uncountable(id) {
                        engine.count_first(id, cx);
                    }
                }
            }
            Act::ShowPopular => {
                engine.begins.shows_popular = true;
                cx.emit(Changed::Projects);
            }
            Act::Offer => {
                engine.begins.needs_one = true;
                engine.offer_one(cx);
            }
            Act::Get => engine.get_offered(cx),
        });
        None
    }
}

/// For somebody with few packs or none.
#[derive(Default)]
pub(crate) struct Begins {
    shows_popular: bool,
    needs_one: bool,
    offer: Offering,
}

#[derive(Default)]
enum Offering {
    /// Nobody has looked for one.
    #[default]
    Unknown,
    Looking,
    /// Nobody could be asked for one.
    Missed,
    One(Box<One>),
}

/// A pack that is offered, and which version of it.
struct One {
    project: Arc<Project>,
    release: Release,
    /// The translation that comes along.
    meant: Option<Meant>,
}

fn here(engine: &Engine, has_translated: bool, has_official: bool, cx: &App) -> Here {
    let languages = engine.languages(cx);
    let popular = match engine.begins.shows_popular {
        true => engine.popular().unwrap_or_default(),
        false => Arc::default(),
    };
    let covers = popular.iter().map(|project| engine.pictures_of(project).1);
    Here {
        language: languages.map(|languages| language_name(&languages.to)),
        has_translated,
        has_official,
        is_dressed: engine.has_pictures(),
        popular: covers.flatten().map(|cover| art(&cover)).collect(),
        offered: match &engine.begins.offer {
            Offering::Unknown | Offering::Looking => Offered::Looking,
            Offering::Missed => Offered::Nothing,
            Offering::One(one) => Offered::One(Popular {
                name: one.project.name.clone().into(),
                author: one.project.author.clone().into(),
                icon: engine.pictures_of(&one.project).0,
                is_translated: one.meant.is_some(),
            }),
        },
    }
}

impl Engine {
    /// Looks for a popular pack that people have translated, once somebody needs one and nobody has found it yet.
    pub(crate) fn offer_one(&mut self, cx: &mut Context<Self>) {
        let is_open = matches!(self.begins.offer, Offering::Unknown | Offering::Missed);
        if !self.begins.needs_one || !is_open || !self.translating.is_settled() {
            return;
        }
        // This goes on when they are known.
        let Some(popular) = self.popular() else {
            return;
        };
        self.begins.offer = Offering::Looking;
        cx.emit(Changed::Projects);
        let (launcher, site) = (self.launcher.clone(), self.site.clone());
        let into = self.languages(cx).map(|languages| languages.to);
        let into = into.filter(|_| self.translating.finds_shared());
        let find = async move || find(&launcher, &site, &popular, into.as_deref()).await;
        self.work(find, cx, |engine, found, cx| {
            engine.begins.offer = match found {
                Ok(Some(one)) => Offering::One(Box::new(one)),
                Ok(None) => Offering::Missed,
                Err(error) => {
                    log::info!("no pack to begin with: {error}");
                    engine.met(&error, cx);
                    Offering::Missed
                }
            };
            cx.emit(Changed::Projects);
        });
    }

    fn get_offered(&mut self, cx: &mut Context<Self>) {
        if let Offering::One(one) = std::mem::take(&mut self.begins.offer) {
            let One {
                project,
                release,
                meant,
            } = *one;
            self.install_meant((*project).clone(), &release, None, None, meant, cx);
        }
    }
}

/// The first of them that people have translated into this language, or without any the first there is.
async fn find(
    launcher: &Launcher,
    site: &WebClient,
    popular: &[Arc<Project>],
    into: Option<&str>,
) -> Result<Option<One>, Error> {
    if let Some(into) = into
        && let Some(one) = find_translated(launcher, site, popular, into).await?
    {
        return Ok(Some(one));
    }
    let Some(project) = popular.first() else {
        return Ok(None);
    };
    let cancel = CancellationToken::new();
    let releases = launcher.releases(project.site, &project.id, &cancel);
    let release = best(releases.await?);
    Ok(release.map(|release| One {
        project: project.clone(),
        release,
        meant: None,
    }))
}

async fn find_translated(
    launcher: &Launcher,
    site: &WebClient,
    popular: &[Arc<Project>],
    into: &str,
) -> Result<Option<One>, Error> {
    let cancel = CancellationToken::new();
    for project in popular {
        let Some(record) = as_if_here(project) else {
            continue;
        };
        let Some(question) = shared::question(&record, into) else {
            continue;
        };
        let offers = match shared::offers(site, &question, &record, &cancel).await {
            Ok(offers) => offers,
            // Then it won't say anything about the others either.
            Err(error) => {
                log::info!("nobody says which popular packs are translated: {error}");
                break;
            }
        };
        if offers.is_empty() {
            continue;
        }
        let releases = launcher.releases(project.site, &project.id, &cancel);
        if let Some((release, offer)) = translated(releases.await?, &offers) {
            return Ok(Some(One {
                project: project.clone(),
                release,
                meant: Some(offer.meant(into)),
            }));
        }
    }
    Ok(None)
}

/// The newest version of a pack that one of these was made for, the best ones first. Without any the one its maker would have
/// everybody play: then of the translation only comes in what fits it all the same.
fn translated(releases: Vec<Release>, offers: &[Offer]) -> Option<(Release, &Offer)> {
    // From the last one on, as of two that are for the same version the later one is taken here.
    let made_for = offers.iter().rev().filter_map(|offer| {
        let release = Release::called(&offer.version, &releases)?;
        Some((release, offer))
    });
    match made_for.max_by_key(|(release, _)| release.published) {
        Some((release, offer)) => Some((release.clone(), offer)),
        None => Some((best(releases)?, offers.first()?)),
    }
}

/// What the record of a pack from a site would say, as far as moru.gg is asked by it.
fn as_if_here(project: &Project) -> Option<Instance> {
    let version = Version {
        game: project.games.first()?.clone(),
        loader: None,
    };
    let mut record = Instance::new(&project.name, &version).ok()?;
    record.source = Some(launcher::Source {
        site: project.site,
        project: Some(project.id.clone()),
        version: None,
        name: project.name.clone(),
        version_name: String::new(),
    });
    Some(record)
}
