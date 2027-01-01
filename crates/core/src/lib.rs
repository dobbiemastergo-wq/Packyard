//! Everything Packyard does that isn't user interface: storing packs and
//! skins, finding and downloading mods, updating them safely, and reading and
//! writing pack files.

mod accounts;
mod advancements;
mod api;
mod archive;
mod block_models;
mod build_file;
mod collection;
mod config;
mod content;
mod crash;
mod curseforge;
mod dependencies;
mod error;
mod extras;
mod file_id;
#[cfg(windows)]
mod file_type;
mod friends;
mod game;
mod game_options;
mod graphics;
mod halt;
mod halving;
mod handoff;
mod home;
mod inside;
mod jar;
mod java;
mod join;
mod kind;
mod level;
#[cfg(windows)]
mod link_type;
mod loaders;
mod log_link;
mod minecraft;
mod model;
mod modpacks;
mod modrinth_app;
mod mrpack;
mod nbt;
mod news;
mod ore_heights;
mod other_apps;
mod other_packs;
mod own_log;
mod pack_format;
mod packs_folder;
mod pages;
mod paths;
mod picture;
mod players;
mod privacy;
mod project_page;
mod public_servers;
mod recipes;
mod resolve;
mod rules;
mod search;
mod seed_map;
mod server_pack;
mod server_status;
mod settings;
mod share_code;
mod shortcut;
mod skins;
mod speed;
mod store;
mod versions;

pub use accounts::{
    ACCOUNTS, Account, AccountList, Accounts, Attempt, Cape, Problem as AccountProblem, Session,
    forget_accounts,
};
pub use advancements::{Advancement, AdvancementTab};
pub use api::{Api, Endpoints, Project, SearchHit, SearchPage, Version};
pub use block_models::{BlockModels, block_models, game_textures};
pub use build_file::{Build, Material, Plan, open_build};
pub use collection::{Collection, Item};
pub use config::{ConfigSetting, ConfigValue};
pub use dependencies::{DependencyMap, Link, Related};
pub use error::{Error, Result};
pub use extras::Extra;
#[cfg(windows)]
pub use file_type::FileType;
pub use friends::{E4MC, Friend, FriendList};
pub use game::{force_stop, playing, stop};
pub use graphics::cards as graphics_cards;
pub use halt::Stop;
pub use halving::Answer;
pub use handoff::{
    Launcher, UnusedVersion, can_close_launcher, close_launcher, launcher_is_open, open_launcher,
};
pub use home::data_folder;
pub use java::Java;
pub use join::{Address, Destination};
pub use kind::Kind;
#[cfg(windows)]
pub use link_type::LinkType;
pub use model::{Dependency, DependencyKind, Loader, Pack, PackFile};
pub use modrinth_app::ModrinthApp;
pub use mrpack::{Preview, preview};
pub use news::NewsItem;
pub use ore_heights::{Place as OrePlace, Spread as OreSpread, ore_places, ore_versions};
pub use other_apps::{App, AppPack, OtherApps};
pub use own_log::{note as note_own, start as start_own_log};
pub use packs_folder::{NewPlace, PacksFolder};
pub use pages::{
    Contained, Found, InstallLink, LINKS, Made, Maker, MakerKind, ModpackContents, ModpackVersion,
    PageKind,
};
pub use picture::save_picture;
pub use players::{Players, WornSkin};
pub use project_page::{
    Donation, Member, Organization, PageLicense, Picture, ProjectPage, VersionChoice,
};
pub use public_servers::{PublicServer, ServerContent, ServerPage};
pub use recipes::{ItemIcons, Recipe, RecipeBook, RecipeItem, RecipesOf, Slot, newest_game};
pub use resolve::Wanted;
pub use search::{Filter, Sort};
pub use seed_map::{
    MapBiome, MapDimension, MapInfo, MapStructure, Place, Places, SeedSearch, SeedView, TILE, Want,
    find_seed, map_info, map_places, map_spawn, map_tile, nearest_biome, nearest_structure,
    route_places, typed_seed,
};
pub use server_pack::ServerPack;
pub use server_status::{ServerStatus, server_status};
pub use settings::{Defaults, LaunchOptions, MemoryAdvice, MemoryCheck, PackSettings, Window};
pub use shortcut::{Desktop, PLAY, PLAY_WORLD, Shortcut};
pub use skins::{Arms, Skin, SkinList, SkinStore};
pub use store::{
    AddOutcome, AddedDataPack, AddedFiles, Adding, AddingDataPack, Applied, Area, AreaChoices,
    AreaDimension, Basics, Broken, ByHand, Carried, Cause, Change, ChangeKind, Claimed, Collected,
    CollectionNews, ConfigChanged, ConfigFile, ConfigPage, ConfigUndo, Contents, CopyTarget, Cover,
    Crash, CrashMod, DataPack, Death, Faster, Fate, Following, FriendsMod, HeldBack, Imported,
    KeyClash, KeyUse, Keys, Land, LandChoice, LastRun, LauncherWorld, LeftOut, Listed, LogFile,
    LogKind, LogText, Map, Missed, Missing, MissingMod, ModGroup, MoveReport, MovedMod, NewPack,
    NewPackSettings, NewerVersion, NewerVersions, Origin, OwnPicture, PackChange, PackInfo,
    PackList, PackScreenshot, PackSettingsPage, PackSharing, PackVersion, PlayBackups, PlayMoment,
    PlayTime, PlayedWorld, Port, Position, Problem, RecentServer, RecentWorld, Removal, Repaired,
    Risk, RuleChange, RunState, Schematic, Screenshot, Search, SearchStep, SearchedMod, SeedWorld,
    Server, SettingsCopy, ShaderMod, ShareCode, SharedPack, SharingChoices, SharingReport, SlowMod,
    Snapshot, Sorted, Source, SpeedRun, StandIns, Standing, StartFrom, Started, Store,
    StoredBackup, StoredPack, Suggestion, Suspect, Switched, TestOutcome, TestReport, Trial,
    Unchecked, Update, UpdateReport, Waiting, Waypoint, WholeApplied, WholeChoices, WholeReport,
    Working, WorldBackup, WorldChanges, WorldDetails, WorldInfo, WorldRule, WorldTile,
};

/// Called with (files finished, files in total) while downloads run.
pub type Progress<'a> = &'a (dyn Fn(usize, usize) + Send + Sync);
