//! Windows runtimes that apps assume are already on the machine.
//!
//! Windows carries the Visual C++ 6 runtime (MFC42) itself, so old apps never
//! ship it, and Wine has no builtin for it. For later Visual C++ runtimes,
//! apps expect that Microsoft's redistributable was installed; Wine's builtins
//! cover the C and C++ runtime but no MFC. Wine's own files are never replaced,
//! so a pack is only for what they lack.
//!
//! These files are Microsoft's, so Exevery does not redistribute them: they
//! are fetched from Microsoft once (or a mirror holding the same bytes),
//! pinned by sha256, unpacked in-process without running anything, and kept
//! in `<data-dir>/redist/<pack>/` (32-bit) and `<data-dir>/redist/<pack>/x64/`
//! (64-bit). An app gets them from there when it opens.
//! Launches never touch the network; only `redist ensure` does, which the
//! shell runs in the background and before opening an app that needs a pack
//! the cache lacks.
//!
//! Which file comes out of which download and its sha256 are taken from
//! winetricks (LGPL-2.1+; data only, no code; see THIRD_PARTY_NOTICES.md).
//! Where this departs from winetricks it says why next to the pack.
use anyhow::{Context, Result, bail};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{Cursor, Read},
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Arch {
    X86,
    X64,
}

impl Arch {
    pub const ALL: [Arch; 2] = [Arch::X86, Arch::X64];

    pub fn from_pe_machine(machine: u16) -> Option<Arch> {
        match machine {
            0x014c => Some(Arch::X86),
            0x8664 => Some(Arch::X64),
            _ => None,
        }
    }

    /// Where this architecture's files sit inside a pack directory. 32-bit
    /// files are at the top, as in every other pack source
    /// (`<instance>/dependencies/<pack>`).
    pub fn pack_subdir(self, pack_dir: &Path) -> PathBuf {
        match self {
            Arch::X86 => pack_dir.to_path_buf(),
            Arch::X64 => pack_dir.join("x64"),
        }
    }
}

/// Where a download can be fetched from, and the exact bytes expected there.
#[derive(Debug, Clone, Copy)]
pub struct RedistSource {
    pub url: &'static str,
    pub sha256: &'static str,
}

/// One redistributable and what is taken out of it.
#[derive(Debug, Clone)]
pub struct RedistDownload {
    /// Microsoft's URL first, then mirrors. A mirror may hold a differently
    /// signed build of the same redistributable (Microsoft re-signed several
    /// in 2021), so each source carries its own pin; a source whose bytes do
    /// not match its pin is refused, and a mirror is trusted no further than
    /// its hash.
    pub sources: &'static [RedistSource],
    /// DLLs taken out, by name, for each architecture.
    pub x86: &'static [&'static str],
    pub x64: &'static [&'static str],
}

impl RedistDownload {
    pub fn files(&self, arch: Arch) -> &'static [&'static str] {
        match arch {
            Arch::X86 => self.x86,
            Arch::X64 => self.x64,
        }
    }
}

#[derive(Debug, Clone)]
pub struct RedistPack {
    /// Matches `container::REDISTRIBUTABLE_CATALOG`, which decides from a
    /// game's imports which packs it needs.
    pub pack_id: &'static str,
    pub downloads: &'static [RedistDownload],
}

/// Wayback Machine copy of a Microsoft URL, at a capture whose bytes match
/// the pin. Raw bytes (`id_`), not the archive's HTML wrapper.
macro_rules! wayback {
    ($stamp:literal, $url:literal) => {
        concat!("https://web.archive.org/web/", $stamp, "id_/", $url)
    };
}

/// Visual C++ 6.0 SP6. The same file and hash winetricks' `vcrun6` uses;
/// Microsoft still serves it (the `_enu` variant is gone).
pub const VCRUN6: RedistPack = RedistPack {
    pack_id: "vcrun6",
    downloads: &[RedistDownload {
        sources: &[
            RedistSource {
                url: "https://download.microsoft.com/download/vc60pro/Update/2/W9XNT4/EN-US/VC6RedistSetup_deu.exe",
                sha256: "c2eb91d9c4448d50e46a32fecbcc3b418706d002beab9b5f4981de552098cee7",
            },
            RedistSource {
                url: wayback!(
                    "2023",
                    "https://download.microsoft.com/download/vc60pro/Update/2/W9XNT4/EN-US/VC6RedistSetup_deu.exe"
                ),
                sha256: "c2eb91d9c4448d50e46a32fecbcc3b418706d002beab9b5f4981de552098cee7",
            },
        ],
        x86: &["mfc42.dll", "mfc42u.dll", "msvcp60.dll", "msvcirt.dll"],
        x64: &[],
    }],
};

/// Visual C++ 2005 SP1 (8.0.50727.6195, MS11-025). MFC only — winetricks'
/// `mfc80` verb. Its CRT (msvcr80/msvcp80) is a side-by-side assembly: an app
/// binds to it through `winsxs`, where Wine's builtin manifests answer, so a
/// native copy outside `winsxs` would never be loaded (Windows refuses it
/// too, R6034). The builtin CRT stays.
pub const VCRUN2005: RedistPack = RedistPack {
    pack_id: "vcrun2005",
    downloads: &[
        RedistDownload {
            sources: &[
                RedistSource {
                    url: "https://download.microsoft.com/download/8/B/4/8B42259F-5D70-43F4-AC2E-4B208FD8D66A/vcredist_x86.EXE",
                    sha256: "8648c5fc29c44b9112fe52f9a33f80e7fc42d10f3b5b42b2121542a13e44adfd",
                },
                RedistSource {
                    url: wayback!(
                        "2023",
                        "https://download.microsoft.com/download/8/B/4/8B42259F-5D70-43F4-AC2E-4B208FD8D66A/vcredist_x86.EXE"
                    ),
                    sha256: "8648c5fc29c44b9112fe52f9a33f80e7fc42d10f3b5b42b2121542a13e44adfd",
                },
            ],
            x86: &["mfc80.dll", "mfc80u.dll", "mfcm80.dll", "mfcm80u.dll"],
            x64: &[],
        },
        RedistDownload {
            sources: &[
                RedistSource {
                    url: "https://download.microsoft.com/download/8/B/4/8B42259F-5D70-43F4-AC2E-4B208FD8D66A/vcredist_x64.EXE",
                    sha256: "4487570bd86e2e1aac29db2a1d0a91eb63361fcaac570808eb327cd4e0e2240d",
                },
                RedistSource {
                    url: wayback!(
                        "2023",
                        "https://download.microsoft.com/download/8/B/4/8B42259F-5D70-43F4-AC2E-4B208FD8D66A/vcredist_x64.EXE"
                    ),
                    sha256: "4487570bd86e2e1aac29db2a1d0a91eb63361fcaac570808eb327cd4e0e2240d",
                },
            ],
            x86: &[],
            x64: &["mfc80.dll", "mfc80u.dll", "mfcm80.dll", "mfcm80u.dll"],
        },
    ],
};

/// Visual C++ 2008 SP1 (9.0.30729.6161). MFC only, for the same side-by-side
/// reason as 2005 — winetricks' `mfc90` verb.
pub const VCRUN2008: RedistPack = RedistPack {
    pack_id: "vcrun2008",
    downloads: &[
        RedistDownload {
            sources: &[
                RedistSource {
                    url: "https://download.microsoft.com/download/5/D/8/5D8C65CB-C849-4025-8E95-C3966CAFD8AE/vcredist_x86.exe",
                    sha256: "8742bcbf24ef328a72d2a27b693cc7071e38d3bb4b9b44dec42aa3d2c8d61d92",
                },
                RedistSource {
                    url: wayback!(
                        "2023",
                        "https://download.microsoft.com/download/5/D/8/5D8C65CB-C849-4025-8E95-C3966CAFD8AE/vcredist_x86.exe"
                    ),
                    sha256: "8742bcbf24ef328a72d2a27b693cc7071e38d3bb4b9b44dec42aa3d2c8d61d92",
                },
            ],
            x86: &["mfc90.dll", "mfc90u.dll", "mfcm90.dll", "mfcm90u.dll"],
            x64: &[],
        },
        RedistDownload {
            sources: &[
                RedistSource {
                    url: "https://download.microsoft.com/download/5/D/8/5D8C65CB-C849-4025-8E95-C3966CAFD8AE/vcredist_x64.exe",
                    sha256: "c5e273a4a16ab4d5471e91c7477719a2f45ddadb76c7f98a38fa5074a6838654",
                },
                RedistSource {
                    url: wayback!(
                        "2023",
                        "https://download.microsoft.com/download/5/D/8/5D8C65CB-C849-4025-8E95-C3966CAFD8AE/vcredist_x64.exe"
                    ),
                    sha256: "c5e273a4a16ab4d5471e91c7477719a2f45ddadb76c7f98a38fa5074a6838654",
                },
            ],
            x86: &[],
            x64: &["mfc90.dll", "mfc90u.dll", "mfcm90.dll", "mfcm90u.dll"],
        },
    ],
};

const VC100_FILES: &[&str] = &[
    "mfc100.dll",
    "mfc100u.dll",
    "mfcm100.dll",
    "mfcm100u.dll",
    "msvcp100.dll",
    "msvcr100.dll",
    "vcomp100.dll",
    "atl100.dll",
];

/// Visual C++ 2010 SP1. No side-by-side from here on, so the CRT is taken
/// too, as winetricks' `vcrun2010` does.
pub const VCRUN2010: RedistPack = RedistPack {
    pack_id: "vcrun2010",
    downloads: &[
        RedistDownload {
            sources: &[
                RedistSource {
                    url: "https://download.microsoft.com/download/5/B/C/5BC5DBB3-652D-4DCE-B14A-475AB85EEF6E/vcredist_x86.exe",
                    sha256: "31d32fa39d52cac9a765a43660431f7a127eee784b54b2f5e2af3e2b763a1af8",
                },
                RedistSource {
                    url: wayback!(
                        "2023",
                        "https://download.microsoft.com/download/5/B/C/5BC5DBB3-652D-4DCE-B14A-475AB85EEF6E/vcredist_x86.exe"
                    ),
                    sha256: "31d32fa39d52cac9a765a43660431f7a127eee784b54b2f5e2af3e2b763a1af8",
                },
            ],
            x86: VC100_FILES,
            x64: &[],
        },
        RedistDownload {
            sources: &[
                RedistSource {
                    url: "https://download.microsoft.com/download/A/8/0/A80747C3-41BD-45DF-B505-E9710D2744E0/vcredist_x64.exe",
                    sha256: "2fddbc3aaaab784c16bc673c3bae5f80929d5b372810dbc28649283566d33255",
                },
                RedistSource {
                    url: wayback!(
                        "2023",
                        "https://download.microsoft.com/download/A/8/0/A80747C3-41BD-45DF-B505-E9710D2744E0/vcredist_x64.exe"
                    ),
                    sha256: "2fddbc3aaaab784c16bc673c3bae5f80929d5b372810dbc28649283566d33255",
                },
            ],
            x86: &[],
            x64: VC100_FILES,
        },
    ],
};

const VC110_FILES: &[&str] = &[
    "mfc110.dll",
    "mfc110u.dll",
    "mfcm110.dll",
    "mfcm110u.dll",
    "msvcp110.dll",
    "msvcr110.dll",
    "vcomp110.dll",
    "atl110.dll",
];

/// Visual C++ 2012 Update 4 (11.0.61030).
pub const VCRUN2012: RedistPack = RedistPack {
    pack_id: "vcrun2012",
    downloads: &[
        RedistDownload {
            sources: &[
                RedistSource {
                    url: "https://download.microsoft.com/download/1/6/B/16B06F60-3B20-4FF2-B699-5E9B7962F9AE/VSU_4/vcredist_x86.exe",
                    sha256: "b924ad8062eaf4e70437c8be50fa612162795ff0839479546ce907ffa8d6e386",
                },
                RedistSource {
                    url: wayback!(
                        "2000",
                        "https://download.microsoft.com/download/1/6/B/16B06F60-3B20-4FF2-B699-5E9B7962F9AE/VSU_4/vcredist_x86.exe"
                    ),
                    sha256: "b924ad8062eaf4e70437c8be50fa612162795ff0839479546ce907ffa8d6e386",
                },
            ],
            x86: VC110_FILES,
            x64: &[],
        },
        RedistDownload {
            sources: &[
                RedistSource {
                    url: "https://download.microsoft.com/download/1/6/B/16B06F60-3B20-4FF2-B699-5E9B7962F9AE/VSU_4/vcredist_x64.exe",
                    sha256: "681be3e5ba9fd3da02c09d7e565adfa078640ed66a0d58583efad2c1e3cc4064",
                },
                RedistSource {
                    url: wayback!(
                        "2000",
                        "https://download.microsoft.com/download/1/6/B/16B06F60-3B20-4FF2-B699-5E9B7962F9AE/VSU_4/vcredist_x64.exe"
                    ),
                    sha256: "681be3e5ba9fd3da02c09d7e565adfa078640ed66a0d58583efad2c1e3cc4064",
                },
            ],
            x86: &[],
            x64: VC110_FILES,
        },
    ],
};

const VC120_FILES: &[&str] = &[
    "mfc120.dll",
    "mfc120u.dll",
    "mfcm120.dll",
    "mfcm120u.dll",
    "msvcp120.dll",
    "msvcr120.dll",
    "vcomp120.dll",
];

/// Visual C++ 2013 (12.0.40660, KB3179560). This redistributable
/// has no atl120; Wine's builtin stays.
pub const VCRUN2013: RedistPack = RedistPack {
    pack_id: "vcrun2013",
    downloads: &[
        RedistDownload {
            sources: &[
                RedistSource {
                    url: "https://download.microsoft.com/download/0/5/6/056dcda9-d667-4e27-8001-8a0c6971d6b1/vcredist_x86.exe",
                    sha256: "89f4e593ea5541d1c53f983923124f9fd061a1c0c967339109e375c661573c17",
                },
                RedistSource {
                    url: wayback!(
                        "2000",
                        "https://download.microsoft.com/download/0/5/6/056dcda9-d667-4e27-8001-8a0c6971d6b1/vcredist_x86.exe"
                    ),
                    sha256: "89f4e593ea5541d1c53f983923124f9fd061a1c0c967339109e375c661573c17",
                },
            ],
            x86: VC120_FILES,
            x64: &[],
        },
        RedistDownload {
            sources: &[
                RedistSource {
                    url: "https://download.microsoft.com/download/0/5/6/056dcda9-d667-4e27-8001-8a0c6971d6b1/vcredist_x64.exe",
                    sha256: "20e2645b7cd5873b1fa3462b99a665ac8d6e14aae83ded9d875fea35ffdd7d7e",
                },
                RedistSource {
                    url: wayback!(
                        "2000",
                        "https://download.microsoft.com/download/0/5/6/056dcda9-d667-4e27-8001-8a0c6971d6b1/vcredist_x64.exe"
                    ),
                    sha256: "20e2645b7cd5873b1fa3462b99a665ac8d6e14aae83ded9d875fea35ffdd7d7e",
                },
            ],
            x86: &[],
            x64: VC120_FILES,
        },
    ],
};

const VC140_FILES: &[&str] = &[
    "concrt140.dll",
    "msvcp140.dll",
    "msvcp140_1.dll",
    "msvcp140_2.dll",
    "msvcp140_atomic_wait.dll",
    "msvcp140_codecvt_ids.dll",
    "vcomp140.dll",
    "vcruntime140.dll",
    "mfc140.dll",
    "mfc140u.dll",
    "mfcm140.dll",
    "mfcm140u.dll",
];

const VC140_X64_FILES: &[&str] = &[
    "concrt140.dll",
    "msvcp140.dll",
    "msvcp140_1.dll",
    "msvcp140_2.dll",
    "msvcp140_atomic_wait.dll",
    "msvcp140_codecvt_ids.dll",
    "vcomp140.dll",
    "vcruntime140.dll",
    "vcruntime140_1.dll",
    "mfc140.dll",
    "mfc140u.dll",
    "mfcm140.dll",
    "mfcm140u.dll",
];

/// Visual C++ 2015–2026 (one binary-compatible runtime, 14.50.35719). Pinned to
/// Microsoft's versioned URL, whose hex segment is the file's own sha256,
/// rather than the `aka.ms` alias winetricks uses, whose bytes move with every
/// release. Files as winetricks' `vcrun2022`/`vcrun2026`; vcamp140 and
/// vccorlib140 (C++ AMP, C++/CX) are not taken. ucrtbase is not part of this
/// redistributable and stays builtin.
pub const VCRUN2022: RedistPack = RedistPack {
    pack_id: "vcrun2022",
    downloads: &[
        RedistDownload {
            sources: &[
                RedistSource {
                    url: "https://download.visualstudio.microsoft.com/download/pr/6f02464a-5e9b-486d-a506-c99a17db9a83/E7267C1BDF9237C0B4A28CF027C382B97AA909934F84F1C92D3FB9F04173B33E/VC_redist.x86.exe",
                    sha256: "e7267c1bdf9237c0b4a28cf027c382b97aa909934f84f1c92d3fb9f04173b33e",
                },
                RedistSource {
                    url: wayback!(
                        "2000",
                        "https://download.visualstudio.microsoft.com/download/pr/6f02464a-5e9b-486d-a506-c99a17db9a83/E7267C1BDF9237C0B4A28CF027C382B97AA909934F84F1C92D3FB9F04173B33E/VC_redist.x86.exe"
                    ),
                    sha256: "e7267c1bdf9237c0b4a28cf027c382b97aa909934f84f1c92d3fb9f04173b33e",
                },
            ],
            x86: VC140_FILES,
            x64: &[],
        },
        RedistDownload {
            sources: &[
                RedistSource {
                    url: "https://download.visualstudio.microsoft.com/download/pr/6f02464a-5e9b-486d-a506-c99a17db9a83/8995548DFFFCDE7C49987029C764355612BA6850EE09A7B6F0FDDC85BDC5C280/VC_redist.x64.exe",
                    sha256: "8995548dfffcde7c49987029c764355612ba6850ee09a7b6f0fddc85bdc5c280",
                },
                RedistSource {
                    url: wayback!(
                        "2000",
                        "https://download.visualstudio.microsoft.com/download/pr/6f02464a-5e9b-486d-a506-c99a17db9a83/8995548DFFFCDE7C49987029C764355612BA6850EE09A7B6F0FDDC85BDC5C280/VC_redist.x64.exe"
                    ),
                    sha256: "8995548dfffcde7c49987029c764355612ba6850ee09a7b6f0fddc85bdc5c280",
                },
            ],
            x86: &[],
            x64: VC140_X64_FILES,
        },
    ],
};

/// Visual Basic 6.0 SP6 runtime (KB290887). Every Windows install carries
/// msvbvm60.dll and Wine has no builtin for it, so VB6 programs fail to load
/// without it.
///
/// Microsoft no longer serves the package; the captures below hold the same
/// bytes. Only msvbvm60.dll is taken out: the package also carries oleaut32,
/// olepro32, comcat and asycfilt, which Wine has builtins for and which must
/// not be replaced for every app that uses VB6.
pub const VB6RUN: RedistPack = RedistPack {
    pack_id: "vb6run",
    downloads: &[RedistDownload {
        sources: &[
            // Microsoft's own address answers 404; it stays first as the
            // canonical one.
            RedistSource {
                url: "https://download.microsoft.com/download/5/a/d/5ad868a0-8ecd-4bb0-a882-fe53eb7ef348/VB6.0-KB290887-X86.exe",
                sha256: "467b5a10c369865f2021d379fc0933cb382146b702bbca4bcb703fc86f4322bb",
            },
            RedistSource {
                url: wayback!(
                    "20070204154430",
                    "https://download.microsoft.com/download/5/a/d/5ad868a0-8ecd-4bb0-a882-fe53eb7ef348/VB6.0-KB290887-X86.exe"
                ),
                sha256: "467b5a10c369865f2021d379fc0933cb382146b702bbca4bcb703fc86f4322bb",
            },
            RedistSource {
                url: wayback!(
                    "20050715102612",
                    "http://download.microsoft.com/download/5/a/d/5ad868a0-8ecd-4bb0-a882-fe53eb7ef348/VB6.0-KB290887-X86.exe"
                ),
                sha256: "467b5a10c369865f2021d379fc0933cb382146b702bbca4bcb703fc86f4322bb",
            },
        ],
        x86: &["msvbvm60.dll"],
        x64: &[],
    }],
};

/// Every pack that can be fetched. Microsoft's .NET Framework is not a pack:
/// see [`crate::dotnet`].
pub const PACKS: &[RedistPack] = &[
    VCRUN6, VCRUN2005, VCRUN2008, VCRUN2010, VCRUN2012, VCRUN2013, VCRUN2022, VB6RUN,
];

/// Fetched for every app when the setting is on, needed or not.
pub const COMMON_RUNTIMES: &[RedistPack] = &[VCRUN6];

pub fn pack(pack_id: &str) -> Option<&'static RedistPack> {
    PACKS.iter().find(|p| p.pack_id == pack_id)
}

pub fn cache_dir(data_dir: &Path, pack_id: &str) -> PathBuf {
    data_dir.join("redist").join(pack_id)
}

fn download_ready(dir: &Path, download: &RedistDownload) -> bool {
    Arch::ALL.iter().all(|&arch| {
        let sub = arch.pack_subdir(dir);
        download.files(arch).iter().all(|f| sub.join(f).is_file())
    })
}

pub fn is_ready(data_dir: &Path, pack: &RedistPack) -> bool {
    let dir = cache_dir(data_dir, pack.pack_id);
    pack.downloads.iter().all(|d| download_ready(&dir, d))
}

/// The user's choice; on unless they turned it off.
pub fn enabled(data_dir: &Path) -> bool {
    crate::metrics::read_settings(data_dir)
        .map(|s| s.common_windows_runtimes.unwrap_or(true))
        .unwrap_or(true)
}

pub fn set_enabled(data_dir: &Path, on: bool) -> Result<()> {
    crate::metrics::update_settings(data_dir, |s| s.common_windows_runtimes = Some(on))?;
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct PackStatus {
    pub pack_id: String,
    pub ready: bool,
    pub common: bool,
    pub urls: Vec<&'static str>,
    pub cache_dir: String,
}

pub fn status(data_dir: &Path) -> Vec<PackStatus> {
    PACKS
        .iter()
        .map(|p| PackStatus {
            pack_id: p.pack_id.to_string(),
            ready: is_ready(data_dir, p),
            urls: p
                .downloads
                .iter()
                .flat_map(|d| d.sources.iter().map(|s| s.url))
                .collect(),
            common: COMMON_RUNTIMES.iter().any(|c| c.pack_id == p.pack_id),
            cache_dir: cache_dir(data_dir, p.pack_id).display().to_string(),
        })
        .collect()
}

#[derive(Debug, PartialEq, Eq)]
pub enum EnsureOutcome {
    AlreadyReady,
    Downloaded,
}

/// Download, verify and unpack whatever of `pack` the cache lacks. Nothing
/// from a download is executed. Each file lands by rename, so a reader never
/// sees a half-written DLL.
pub fn ensure(data_dir: &Path, pack: &RedistPack) -> Result<EnsureOutcome> {
    let target = cache_dir(data_dir, pack.pack_id);
    let mut outcome = EnsureOutcome::AlreadyReady;
    for (index, download) in pack.downloads.iter().enumerate() {
        if download_ready(&target, download) {
            continue;
        }
        let redist_root = data_dir.join("redist");
        fs::create_dir_all(&redist_root)
            .with_context(|| format!("failed to create {}", redist_root.display()))?;
        let work = redist_root.join(format!(
            ".tmp-{}-{index}-{}",
            pack.pack_id,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&work);
        fs::create_dir_all(&work)?;
        let result = fetch_into(pack.pack_id, download, &work, &target);
        let _ = fs::remove_dir_all(&work);
        result?;
        outcome = EnsureOutcome::Downloaded;
    }
    Ok(outcome)
}

fn fetch_into(pack_id: &str, download: &RedistDownload, work: &Path, target: &Path) -> Result<()> {
    let file = work.join("download.bin");
    let mut failures = Vec::new();
    let mut fetched = None;
    for source in download.sources {
        let _ = fs::remove_file(&file);
        if let Err(err) = crate::download::fetch(source.url, &file, |_| {}) {
            failures.push(format!("{}: {err:#}", source.url));
            continue;
        }
        let actual = sha256_file(&file)?;
        if actual == source.sha256 {
            fetched = Some(*source);
            break;
        }
        failures.push(format!(
            "{}: does not match its pinned sha256 (got {actual})",
            source.url
        ));
    }
    let Some(RedistSource { url, sha256 }) = fetched else {
        bail!(
            "could not fetch {pack_id}; every source failed or did not match its pinned sha256: {}",
            failures.join("; ")
        );
    };

    let bytes = fs::read(&file).with_context(|| format!("failed to read {}", file.display()))?;
    let found = unpack_wanted(&bytes, download.x86, download.x64)
        .with_context(|| format!("failed to unpack {pack_id} from {url}"))?;
    let mut missing = Vec::new();
    for arch in Arch::ALL {
        for name in download.files(arch) {
            if !found.contains_key(&(arch, name.to_string())) {
                missing.push(format!("{name} ({arch:?})"));
            }
        }
    }
    if !missing.is_empty() {
        bail!(
            "{pack_id} download from {url} has no {}",
            missing.join(", ")
        );
    }

    let mut manifest = Vec::new();
    for ((arch, name), data) in &found {
        let dir = arch.pack_subdir(target);
        fs::create_dir_all(&dir).with_context(|| format!("failed to create {}", dir.display()))?;
        let staged = work.join(format!("{arch:?}-{name}"));
        fs::write(&staged, data)?;
        fs::rename(&staged, dir.join(name))
            .with_context(|| format!("failed to move {name} into {}", dir.display()))?;
        manifest.push(serde_json::json!({
            "file": name,
            "arch": arch,
            "sha256": format!("{:x}", Sha256::digest(data)),
        }));
    }
    let source = serde_json::json!({
        "pack_id": pack_id,
        "url": url,
        "sha256": sha256,
        "files": manifest,
    });
    // One record per download, named after the primary pin so a mirror
    // fetch replaces rather than adds to it.
    let source_name = format!("SOURCE-{}.json", &download.sources[0].sha256[..12]);
    let staged = work.join(&source_name);
    fs::write(&staged, serde_json::to_vec_pretty(&source)?)?;
    fs::create_dir_all(target)?;
    fs::rename(&staged, target.join(source_name))?;
    Ok(())
}

// Microsoft wrapped these runtimes in several ways: a cabinet self-extractor
// (VC6, DirectX, 2008), a self-extractor holding an MSI whose files sit in a
// cabinet stream (2005), a self-extractor holding a cabinet holding the files
// (2010), and a WiX Burn bundle, a PE stub followed by cabinets holding the
// packages' own cabinets (2012 onwards). One walk handles all of them: look for
// cabinets and MSI compound files inside the bytes at hand, open them, and
// repeat on what comes out. A DLL is recognised by its own PE header, its
// machine and export name, because installers name files in their own ways
// (`F_CENTRAL_mfc100u_x86`, `msvcp140.dll_amd64`, ...).

const MAX_NESTING: usize = 5;
const MAX_ENTRY_BYTES: u64 = 512 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const CFB_MAGIC: [u8; 8] = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];

type Found = BTreeMap<(Arch, String), Vec<u8>>;

struct Walk<'a> {
    x86: &'a [&'a str],
    x64: &'a [&'a str],
    found: Found,
    total: u64,
}

/// Every wanted DLL inside `bytes`, keyed by architecture and lower-case
/// file name. Only reads; nothing is written or run.
pub fn unpack_wanted(bytes: &[u8], x86: &[&str], x64: &[&str]) -> Result<Found> {
    let mut walk = Walk {
        x86,
        x64,
        found: BTreeMap::new(),
        total: 0,
    };
    walk.visit("", bytes, 0)?;
    Ok(walk.found)
}

impl Walk<'_> {
    fn visit(&mut self, entry_name: &str, bytes: &[u8], depth: usize) -> Result<()> {
        if let Some((machine, export)) = crate::container::pe_machine_and_export_name(bytes) {
            // ARM64X/ARM64EC builds claim AMD64; an x64 app needs the plain x64
            // build.
            let hybrid = crate::container::pe_is_arm64_hybrid(bytes);
            if let Some(arch) = Arch::from_pe_machine(machine).filter(|_| !hybrid) {
                let wanted = match arch {
                    Arch::X86 => self.x86,
                    Arch::X64 => self.x64,
                };
                let base = entry_name
                    .rsplit(['/', '\\'])
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let export = export.map(|e| e.to_ascii_lowercase());
                let hit = wanted
                    .iter()
                    .find(|w| w.eq_ignore_ascii_case(&base))
                    .or_else(|| {
                        wanted
                            .iter()
                            .find(|w| export.as_deref().is_some_and(|e| w.eq_ignore_ascii_case(e)))
                    });
                if let Some(name) = hit {
                    self.keep(arch, name, bytes)
                        .with_context(|| format!("entry {entry_name:?}, {} bytes", bytes.len()))?;
                    return Ok(());
                }
            }
        }
        if depth >= MAX_NESTING {
            return Ok(());
        }
        if bytes.starts_with(&CFB_MAGIC) {
            return self.visit_compound_file(bytes, depth);
        }
        self.visit_cabinets(bytes, depth)
    }

    /// Two copies of one DLL must agree; otherwise the pack would depend on
    /// walk order.
    fn keep(&mut self, arch: Arch, name: &str, bytes: &[u8]) -> Result<()> {
        let key = (arch, name.to_ascii_lowercase());
        if let Some(existing) = self.found.get(&key) {
            if existing.as_slice() != bytes {
                bail!("found two different copies of {name} ({arch:?})");
            }
            return Ok(());
        }
        self.found.insert(key, bytes.to_vec());
        Ok(())
    }

    fn take(&mut self, len: u64) -> Result<()> {
        if len > MAX_ENTRY_BYTES {
            bail!("archive entry of {len} bytes exceeds the {MAX_ENTRY_BYTES}-byte limit");
        }
        self.total += len;
        if self.total > MAX_TOTAL_BYTES {
            bail!("archive unpacks to more than {MAX_TOTAL_BYTES} bytes");
        }
        Ok(())
    }

    fn visit_cabinets(&mut self, bytes: &[u8], depth: usize) -> Result<()> {
        let mut at = 0;
        while let Some(offset) = find_cabinet(bytes, at) {
            let size = cabinet_size(bytes, offset);
            let slice = &bytes[offset..offset + size];
            let Ok(mut cabinet) = cab::Cabinet::new(Cursor::new(slice)) else {
                at = offset + 4;
                continue;
            };
            match read_folders_whole(slice) {
                Some(files) => {
                    for (name, data) in files {
                        self.take(data.len() as u64)?;
                        self.visit(&name, &data, depth + 1)?;
                    }
                }
                None => {
                    let names: Vec<(String, u32)> = cabinet
                        .folder_entries()
                        .flat_map(|folder| {
                            folder
                                .file_entries()
                                .map(|f| (f.name().to_string(), f.uncompressed_size()))
                                .collect::<Vec<_>>()
                        })
                        .collect();
                    for (name, size) in names {
                        self.take(u64::from(size))?;
                        let mut data = Vec::with_capacity(size as usize);
                        cabinet
                            .read_file(&name)
                            .and_then(|mut r| r.read_to_end(&mut data))
                            .with_context(|| format!("failed to read {name} from a cabinet"))?;
                        self.visit(&name, &data, depth + 1)?;
                    }
                }
            }
            at = offset + size;
        }
        Ok(())
    }

    /// An MSI is a compound file; its files sit in cabinet streams.
    fn visit_compound_file(&mut self, bytes: &[u8], depth: usize) -> Result<()> {
        let Ok(mut compound) = cfb::CompoundFile::open(Cursor::new(bytes)) else {
            return Ok(());
        };
        let streams: Vec<(PathBuf, u64)> = compound
            .walk()
            .filter(|e| e.is_stream())
            .map(|e| (e.path().to_path_buf(), e.len()))
            .collect();
        for (path, len) in streams {
            self.take(len)?;
            let mut data = Vec::with_capacity(len as usize);
            compound
                .open_stream(&path)
                .and_then(|mut s| s.read_to_end(&mut data))
                .with_context(|| format!("failed to read stream {}", path.display()))?;
            self.visit("", &data, depth + 1)?;
        }
        Ok(())
    }
}

/// One CFFILE record of a cabinet, as stored.
struct CabFile {
    name: String,
    folder: u16,
    offset: u32,
    size: u32,
    /// Where the record sits in the cabinet, to patch it.
    record_at: usize,
}

fn cabinet_files(cab: &[u8]) -> Option<Vec<CabFile>> {
    let u16_at = |o: usize| Some(u16::from_le_bytes(cab.get(o..o + 2)?.try_into().ok()?));
    let u32_at = |o: usize| Some(u32::from_le_bytes(cab.get(o..o + 4)?.try_into().ok()?));
    let mut at = u32_at(16)? as usize;
    let count = u16_at(28)?;
    let mut files = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let size = u32_at(at)?;
        let offset = u32_at(at + 4)?;
        let folder = u16_at(at + 8)?;
        let name_at = at + 16;
        let len = cab.get(name_at..)?.iter().position(|&b| b == 0)?;
        let name = String::from_utf8_lossy(&cab[name_at..name_at + len]).into_owned();
        files.push(CabFile {
            name,
            folder,
            offset,
            size,
            record_at: at,
        });
        at = name_at + len + 1;
    }
    Some(files)
}

/// Every file of a cabinet, decompressing each folder once.
///
/// A folder is one compressed stream holding many files, and the `cab` crate's
/// per-file reader restarts that stream for every file, which is quadratic:
/// large packages take minutes. So one file record per folder is rewritten, in
/// a private copy, to span the whole folder; reading that one file yields the
/// folder, which is then cut into its files by their recorded offsets. `None`
/// when the cabinet does not suit this (a file continued from another cabinet,
/// or no record with a unique ASCII name to rewrite); the caller then reads
/// file by file.
fn read_folders_whole(cab: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    let files = cabinet_files(cab)?;
    let mut folders: Vec<u16> = files.iter().map(|f| f.folder).collect();
    folders.sort_unstable();
    folders.dedup();
    if folders.iter().any(|&f| f >= 0xfffd) {
        return None;
    }
    let mut out = Vec::with_capacity(files.len());
    for folder in folders {
        let members: Vec<&CabFile> = files.iter().filter(|f| f.folder == folder).collect();
        let end = members
            .iter()
            .map(|f| u64::from(f.offset) + u64::from(f.size))
            .max()?;
        let end = u32::try_from(end).ok()?;
        let carrier = members.iter().find(|f| {
            f.name.is_ascii() && files.iter().filter(|g| g.name == f.name).count() == 1
        })?;
        let mut patched = cab.to_vec();
        patched[carrier.record_at..carrier.record_at + 4].copy_from_slice(&end.to_le_bytes());
        patched[carrier.record_at + 4..carrier.record_at + 8].copy_from_slice(&0u32.to_le_bytes());
        let mut cabinet = cab::Cabinet::new(Cursor::new(patched)).ok()?;
        let mut whole = Vec::with_capacity(end as usize);
        cabinet
            .read_file(&carrier.name)
            .and_then(|mut r| r.read_to_end(&mut whole))
            .ok()?;
        if whole.len() != end as usize {
            return None;
        }
        for f in members {
            let start = f.offset as usize;
            out.push((
                f.name.clone(),
                whole[start..start + f.size as usize].to_vec(),
            ));
        }
    }
    Some(out)
}

/// Offset of the next plausible cabinet header at or after `from`: the
/// `MSCF` signature, a zero reserved field, a declared size that fits, and
/// format version 1.3.
fn find_cabinet(bytes: &[u8], from: usize) -> Option<usize> {
    let mut at = from;
    while at + 36 <= bytes.len() {
        let rel = bytes[at..].windows(4).position(|w| w == b"MSCF")?;
        let offset = at + rel;
        if offset + 36 <= bytes.len()
            && bytes[offset + 4..offset + 8] == [0, 0, 0, 0]
            && bytes[offset + 24] == 3
            && bytes[offset + 25] == 1
        {
            let size = cabinet_size(bytes, offset);
            if size >= 36 && offset + size <= bytes.len() {
                return Some(offset);
            }
        }
        at = offset + 4;
    }
    None
}

fn cabinet_size(bytes: &[u8], offset: usize) -> usize {
    u32::from_le_bytes([
        bytes[offset + 8],
        bytes[offset + 9],
        bytes[offset + 10],
        bytes[offset + 11],
    ]) as usize
}

pub(crate) fn sha256_file(path: &Path) -> Result<String> {
    let mut file =
        fs::File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

// Files the user adds. Some files Windows carries have no download to point at,
// such as VB6's language resources (vb6ko.dll on Korean Windows). The user can
// add such a DLL from their own Windows install or an app's installer. It is
// kept in `<data-dir>/redist/user/` (32-bit) or `<data-dir>/redist/user/x64/`
// (64-bit) and given to every app at launch, only where Wine has nothing by
// that name: it never replaces a Wine builtin or a file an app installed.

/// Largest file accepted. Runtime DLLs are well under this.
const USER_FILE_MAX_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct UserFile {
    pub name: String,
    pub arch: Arch,
    pub size_bytes: u64,
    pub sha256: String,
}

pub fn user_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("redist").join("user")
}

/// The DLLs the user added, 32-bit first, by name.
pub fn user_file_names(data_dir: &Path) -> Vec<(Arch, String)> {
    let mut out = Vec::new();
    for arch in Arch::ALL {
        let mut names: Vec<_> = fs::read_dir(arch.pack_subdir(&user_dir(data_dir)))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().is_file())
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.ends_with(".dll"))
            .collect();
        names.sort();
        out.extend(names.into_iter().map(|name| (arch, name)));
    }
    out
}

/// Every file the user added, with its size and hash.
pub fn user_files(data_dir: &Path) -> Vec<UserFile> {
    user_file_names(data_dir)
        .into_iter()
        .filter_map(|(arch, name)| {
            let path = arch.pack_subdir(&user_dir(data_dir)).join(&name);
            Some(UserFile {
                size_bytes: fs::metadata(&path).ok()?.len(),
                sha256: sha256_file(&path).unwrap_or_default(),
                name,
                arch,
            })
        })
        .collect()
}

/// Architecture of a Windows DLL, or why it is not one Exevery can use.
pub fn user_dll_arch(bytes: &[u8]) -> Result<Arch> {
    if bytes.len() < 0x40 || &bytes[..2] != b"MZ" {
        bail!("not_a_windows_dll: the file is not a Windows executable file");
    }
    if bytes.len() >= 0x60
        && (bytes[0x40..].starts_with(b"Wine builtin DLL")
            || bytes[0x40..].starts_with(b"Wine placeholder DLL"))
    {
        bail!("wine_builtin_file: the file is one of Wine's own placeholders, not a Windows DLL");
    }
    let pe = u32::from_le_bytes(bytes[0x3c..0x40].try_into().unwrap()) as usize;
    if bytes.len() < pe + 24 || &bytes[pe..pe + 4] != b"PE\0\0" {
        bail!("not_a_windows_dll: the file has no PE header");
    }
    let machine = u16::from_le_bytes([bytes[pe + 4], bytes[pe + 5]]);
    let characteristics = u16::from_le_bytes([bytes[pe + 22], bytes[pe + 23]]);
    const IMAGE_FILE_DLL: u16 = 0x2000;
    if characteristics & IMAGE_FILE_DLL == 0 {
        bail!("not_a_windows_dll: the file is a program, not a DLL");
    }
    Arch::from_pe_machine(machine).with_context(|| {
        format!("unsupported_dll_architecture: machine 0x{machine:04x} is neither x86 nor x64")
    })
}

/// Copy a DLL the user picked into the user folder, under its lower-cased
/// name. An existing file of the same name and architecture is replaced.
pub fn add_user_file(data_dir: &Path, src: &Path) -> Result<UserFile> {
    let name = src
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::to_ascii_lowercase)
        .context("not_a_windows_dll: the file has no usable name")?;
    if !name.ends_with(".dll") || name.contains('/') || name.starts_with('.') {
        bail!("not_a_windows_dll: only .dll files can be added");
    }
    let meta = fs::metadata(src).with_context(|| format!("cannot read {}", src.display()))?;
    if !meta.is_file() || meta.len() > USER_FILE_MAX_BYTES {
        bail!("not_a_windows_dll: the file is not a DLL of a usable size");
    }
    let bytes = fs::read(src).with_context(|| format!("cannot read {}", src.display()))?;
    let arch = user_dll_arch(&bytes)?;
    let path = user_file_path(data_dir, &name, arch)?;
    let _guard = crate::json_file::lock(&path)?;
    crate::json_file::PendingFile::prepare(&path, &bytes)?.publish()?;
    Ok(UserFile {
        sha256: format!("{:x}", Sha256::digest(&bytes)),
        size_bytes: bytes.len() as u64,
        name,
        arch,
    })
}

fn user_file_path(data_dir: &Path, name: &str, arch: Arch) -> Result<PathBuf> {
    if !name.ends_with(".dll") || name.contains('/') || name.starts_with('.') {
        bail!("not_a_windows_dll: {name} is not a user file name");
    }
    let dir = arch.pack_subdir(&user_dir(data_dir));
    for parent in dir.ancestors().take_while(|p| *p != data_dir) {
        if parent.is_symlink() {
            bail!("not_a_windows_dll: invalid user file directory");
        }
    }
    Ok(dir.join(name))
}

/// Serialize with imports so an approval cannot remove a replacement DLL.
pub fn remove_user_file(data_dir: &Path, name: &str, arch: Arch, sha256: &str) -> Result<()> {
    let path = user_file_path(data_dir, name, arch)?;
    let _guard = crate::json_file::lock(&path)?;
    if !fs::symlink_metadata(&path)?.is_file() || sha256_file(&path)? != sha256 {
        bail!("runtime_file_changed: review the shared file again");
    }
    fs::remove_file(path)?;
    Ok(())
}
