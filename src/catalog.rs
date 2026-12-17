//! Hand-picked apps for the Home and Apps pages. Built in, so those pages open instantly
//! with no network call. Every id was checked against `winget show`.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Category {
    Popular,
    Games,
    Create,
    Productivity,
    Developer,
    Utilities,
}

impl Category {
    pub const ALL: [Category; 6] = [
        Category::Popular,
        Category::Games,
        Category::Create,
        Category::Productivity,
        Category::Developer,
        Category::Utilities,
    ];
    pub fn title(self) -> &'static str {
        match self {
            Category::Popular => "Popular apps",
            Category::Games => "Gaming",
            Category::Create => "Create & play media",
            Category::Productivity => "Productivity",
            Category::Developer => "Developer tools",
            Category::Utilities => "Utilities",
        }
    }
    pub fn short(self) -> &'static str {
        match self {
            Category::Popular => "Popular",
            Category::Games => "Gaming",
            Category::Create => "Media",
            Category::Productivity => "Productivity",
            Category::Developer => "Developer",
            Category::Utilities => "Utilities",
        }
    }
}

pub struct CatalogApp {
    pub id: &'static str,
    pub name: &'static str,
    pub publisher: &'static str,
    pub blurb: &'static str,
    pub category: Category,
}

const fn app(
    id: &'static str,
    name: &'static str,
    publisher: &'static str,
    blurb: &'static str,
    category: Category,
) -> CatalogApp {
    CatalogApp { id, name, publisher, blurb, category }
}

use Category::*;

pub const CATALOG: &[CatalogApp] = &[
    app("Mozilla.Firefox", "Firefox", "Mozilla", "Fast, private web browser", Popular),
    app("Google.Chrome", "Google Chrome", "Google LLC", "Web browser from Google", Popular),
    app("Brave.Brave", "Brave", "Brave Software", "Browser with built-in ad blocking", Popular),
    app("Discord.Discord", "Discord", "Discord Inc.", "Voice, video and text chat", Popular),
    app("Spotify.Spotify", "Spotify", "Spotify AB", "Music and podcasts", Popular),
    app("VideoLAN.VLC", "VLC media player", "VideoLAN", "Plays almost any video or audio", Popular),
    app("Telegram.TelegramDesktop", "Telegram", "Telegram FZ-LLC", "Fast, synced messaging", Popular),
    app("Zoom.Zoom", "Zoom Workplace", "Zoom", "Video meetings", Popular),
    app("Valve.Steam", "Steam", "Valve", "The biggest PC game store", Games),
    app("EpicGames.EpicGamesLauncher", "Epic Games Launcher", "Epic Games", "Free games every week", Games),
    app("GOG.Galaxy", "GOG GALAXY", "GOG.com", "DRM-free games, all launchers in one", Games),
    app("Mojang.MinecraftLauncher", "Minecraft Launcher", "Mojang", "The official Minecraft launcher", Games),
    app("PrismLauncher.PrismLauncher", "Prism Launcher", "Prism Launcher", "Manage many Minecraft instances", Games),
    app("ElectronicArts.EADesktop", "EA app", "Electronic Arts", "Games from EA", Games),
    app("Ubisoft.Connect", "Ubisoft Connect", "Ubisoft", "Games from Ubisoft", Games),
    app("Playnite.Playnite", "Playnite", "Josef Nemec", "One library for every launcher", Games),
    app("Opera.OperaGX", "Opera GX", "Opera Software", "A browser made for gamers", Games),
    app("OBSProject.OBSStudio", "OBS Studio", "OBS Project", "Record and stream your screen", Create),
    app("GIMP.GIMP.3", "GIMP", "The GIMP Team", "Free photo editor", Create),
    app("KDE.Krita", "Krita", "Krita Foundation", "Digital painting", Create),
    app("BlenderFoundation.Blender", "Blender", "Blender Foundation", "3D modeling and animation", Create),
    app("Audacity.Audacity", "Audacity", "Audacity", "Record and edit audio", Create),
    app("HandBrake.HandBrake", "HandBrake", "The HandBrake Team", "Convert and shrink videos", Create),
    app("ShareX.ShareX", "ShareX", "ShareX Team", "Screenshots and screen recording", Create),
    app("TheDocumentFoundation.LibreOffice", "LibreOffice", "The Document Foundation", "Free office suite", Productivity),
    app("Obsidian.Obsidian", "Obsidian", "Obsidian", "Notes that link together", Productivity),
    app("Notion.Notion", "Notion", "Notion Labs", "Notes, docs and tasks", Productivity),
    app("SlackTechnologies.Slack", "Slack", "Slack Technologies", "Team chat", Productivity),
    app("SumatraPDF.SumatraPDF", "SumatraPDF", "Krzysztof Kowalczyk", "Tiny, fast PDF reader", Productivity),
    app("Bitwarden.Bitwarden", "Bitwarden", "Bitwarden Inc.", "Password manager", Productivity),
    app("Microsoft.VisualStudioCode", "Visual Studio Code", "Microsoft", "Code editor", Developer),
    app("Git.Git", "Git", "Git Community", "Version control", Developer),
    app("Python.Python.3.13", "Python 3.13", "Python Software Foundation", "Python programming language", Developer),
    app("OpenJS.NodeJS.LTS", "Node.js LTS", "OpenJS Foundation", "JavaScript runtime", Developer),
    app("Notepad++.Notepad++", "Notepad++", "Notepad++ Team", "Lightweight code editor", Developer),
    app("Microsoft.WindowsTerminal", "Windows Terminal", "Microsoft", "Modern terminal with tabs", Developer),
    app("7zip.7zip", "7-Zip", "Igor Pavlov", "Open and make zip, 7z, rar files", Utilities),
    app("voidtools.Everything", "Everything", "voidtools", "Find any file instantly", Utilities),
    app("Microsoft.PowerToys", "PowerToys", "Microsoft", "Power-user tools for Windows", Utilities),
    app("qBittorrent.qBittorrent", "qBittorrent", "qBittorrent project", "Open-source torrent client", Utilities),
    app("Malwarebytes.Malwarebytes", "Malwarebytes", "Malwarebytes", "Malware scanner", Utilities),
    app("RevoUninstaller.RevoUninstaller", "Revo Uninstaller", "VS Revo Group", "Remove apps completely", Utilities),
    app("CPUID.CPU-Z", "CPU-Z", "CPUID", "See your PC's hardware", Utilities),
    app("TechPowerUp.GPU-Z", "GPU-Z", "TechPowerUp", "Graphics card info", Utilities),
    app("Rufus.Rufus", "Rufus", "Pete Batard", "Make bootable USB drives", Utilities),
];

/// Apps that take turns on the stage on Home. Each has a sharp logo in assets/icons-big.
pub const FEATURED: &[&str] = &[
    "Valve.Steam",
    "Discord.Discord",
    "Mojang.MinecraftLauncher",
    "Mozilla.Firefox",
    "OBSProject.OBSStudio",
    "BlenderFoundation.Blender",
];

pub fn find(id: &str) -> Option<&'static CatalogApp> {
    CATALOG.iter().find(|a| a.id.eq_ignore_ascii_case(id))
}
