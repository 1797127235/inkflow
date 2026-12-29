//! Shared typed operations for automation clients. All permission checks run here.
use crate::{Store, health, read, themes};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value as V, json};
use std::collections::BTreeMap;
type Reply = anyhow::Result<V>;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    /// Send {id,options?,keys?} and the plugin catalog revision separately. Null values reset overrides.
    plugin: Option<BTreeMap<String, V>>,
    settings: Option<BTreeMap<String, V>>,
    shortcuts: Option<BTreeMap<String, String>>,
    /// On Windows use app, app|class or app|class|exact title and :inline or :panel.
    /// See config_describe.window_rule for inheritance. Window keys apply to this map only.
    /// Lowercase application IDs. Use the executable stem without .exe on
    /// Windows. Keep dots in Linux IDs. Valid values come from config_describe.
    applications: Option<BTreeMap<String, Option<String>>>,
    /// Independent phrase packs, keyed by name. See config_describe for entry format.
    packs: Option<BTreeMap<String, V>>,
    /// Per-pack application allowlists. null removes a restriction.
    pack_scopes: Option<BTreeMap<String, V>>,
    /// Use the revision from preview when changing scopes or deleting a restricted pack.
    revision: Option<String>,
    /// Explicit shortcuts keyed by lowercase code, null deletes one.
    phrases: Option<BTreeMap<String, Option<String>>>,
    #[serde(default)]
    preview: bool,
}
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScopeTest {
    name: String,
    /// Proposed {"applications":["code"]}, or null for all apps.
    proposed: V,
    /// Lowercase simulated app IDs, without the .exe suffix on Windows.
    /// Unknown and incognito controls run automatically.
    applications: Vec<String>,
    /// Built-in template for the synthetic visibility probe. Defaults to the selected built-in. Never runs personal Lua.
    scheme: Option<String>,
}
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
enum Kind {
    #[serde(rename = "plugin")]
    Plugin,
    #[serde(rename = "rime")]
    Rime,
    #[serde(rename = "ui")]
    Ui,
}
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Section {
    kind: Kind,
    /// Default overview lists available parts. Request guide, types or a single example by its listed key.
    part: Option<String>,
}
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Read {
    kind: Kind,
    /// UI and plugin projects return reusable asset references by default. Set true for inline Base64.
    #[serde(default)]
    include_assets: bool,
    /// Omit to read the active UI.
    id: Option<String>,
    /// Optional work hash from versions. revision always names the current work.
    version: Option<String>,
}
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(untagged, deny_unknown_fields)]
pub enum UiAsset {
    Inline(String),
    Object { sha256: String, size: u64 },
}
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Design {
    /// Update an existing studio-* work in place. Requires its revision.
    theme_id: Option<String>,
    revision: Option<String>,
    manifest: BTreeMap<String, V>,
    /// All UI sources, including manifest.entry (.js, .jsx, .ts or .tsx) and any Rune .wgsl fragment shaders as plain text.
    files: BTreeMap<String, String>,
    /// PNG and font filenames declared in manifest.assets. Base64 or a verified project_package upload.
    assets: Option<BTreeMap<String, UiAsset>>,
    #[serde(default)]
    validate_only: bool,
}
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    plugin_id: Option<String>,
    enabled: Option<bool>,
    application: String,
    scheme: Option<String>,
    theme_id: Option<String>,
    revision: String,
}
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    enabled: Option<bool>,
    kind: Kind,
    /// Empty string selects the built-in input scheme.
    id: String,
    /// Required for rime and plugin. Use the respective catalog revision.
    revision: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProgramSource {
    /// Stable personal ID, 1-48 lowercase ASCII letters, digits or underscores.
    id: String,
    name: String,
    /// A template ID from project_list.templates or standalone.
    base: String,
    /// Nested YAML overlay or a complete, self-contained Rime schema.
    yaml: String,
    /// Named part_* YAML files referenced by __include in the main YAML.
    #[serde(default)]
    fragments: BTreeMap<String, String>,
    /// Additional named .dict.yaml sources imported by the main dictionary.
    #[serde(default)]
    dict_tables: BTreeMap<String, String>,
    /// Optional .dict.yaml source. import_tables may reference dict_tables only.
    #[serde(skip_serializing_if = "Option::is_none")]
    dict_yaml: Option<String>,
    /// Named read-only text resources available as inkflow.data(id).
    #[serde(default)]
    data: BTreeMap<String, String>,
    /// Private modules without file extensions. Avoid installed component names.
    #[serde(default)]
    lua: BTreeMap<String, String>,
    /// HTTP endpoints by ID. Each value has url, optional method, content_type, timeout_ms.
    #[serde(default)]
    services: BTreeMap<String, serde_json::Value>,
    /// Optional PsychoScript TS entry points by ID. See project_sdk.
    #[serde(default)]
    scripts: BTreeMap<String, String>,
    /// Set false to omit InkFlow shortcut and dictionary candidates.
    #[serde(default = "enabled")]
    use_entries: bool,
}
fn enabled() -> bool {
    true
}
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Launch {
    id: String,
}
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Removal {
    kind: Kind,
    id: String,
    revision: String,
}
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Package {
    /// stage a file, inspect a ZIP, export a plugin ZIP by id, or import a ZIP with revision and optional activate.
    operation: String,
    /// A flat filename in project_sdk(kind=plugin).exchange
    file: Option<String>,
    /// Standard Base64 chunk. Start at offset 0. Continue with the returned upload_id.
    data: Option<String>,
    offset: Option<u64>,
    upload_id: Option<String>,
    /// Direct HTTPS URL for fetch. Provide expected sha256 and size. Redirects are not followed.
    url: Option<String>,
    sha256: Option<String>,
    size: Option<u64>,
    id: Option<String>,
    revision: Option<String>,
    #[serde(default)]
    activate: bool,
}
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Project {
    /// One or more complete plugin projects. With activate=true enable all. To pin a provider in this batch, put it first and set imports.<name>.version to "batch".
    plugins: Option<Vec<BTreeMap<String,V>>>,
    rime: Option<ProgramSource>,
    /// Optional Rune source to publish and select in the same transaction.
    ui: Option<Design>,
    /// Optional sparse shortcut patch, using config_describe names.
    shortcuts: Option<BTreeMap<String, String>>,
    /// Required with rime or plugins. Current revision of the corresponding catalog.
    revision: Option<String>,
    /// Select immediately after deployment. An update to the active ID always takes effect.
    #[serde(default)]
    activate: bool,
}

pub struct Operations(pub Store);
pub fn error(e: &anyhow::Error) -> V {
    let message = e.to_string();
    let name = message.split_whitespace().next().unwrap_or_default();
    let code = if !name.is_empty() && name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_') {
        name
    } else {
        "operation_failed"
    };
    json!({"code":code,"message":message})
}
impl Operations {
    pub fn open() -> anyhow::Result<Self> {
        let store = Store::open()?;
        #[cfg(windows)]
        anyhow::ensure!(store.installed(), "请使用完整的 InkFlow 程序目录");
        #[cfg(not(windows))]
        anyhow::ensure!(
            store.installed() && store.base.canonicalize()? == store.root,
            "请使用已安装的 InkFlow"
        );
        Ok(Self(store))
    }
    fn run(&self, scope: &str, op: impl FnOnce(Store) -> Reply) -> Reply {
        self.0.require(scope)?;
        op(self.0.clone())
    }
    pub fn config_describe(&self) -> Reply {
        self.run("enabled", |s| s.describe(false))
    }
    pub fn config_export(&self) -> Reply {
        self.run("enabled", |s| s.describe(true))
    }
    pub fn config_apply(&self, args: Edit) -> Reply {
        self.run("enabled",move|s|{
            let mut patch=json!({"settings":args.settings,"shortcuts":args.shortcuts,"applications":args.applications,"packs":args.packs,"pack_scopes":args.pack_scopes,"phrases":args.phrases});
            patch.as_object_mut().unwrap().retain(|_,v|!v.is_null());
            if let Some(options)=args.plugin {
                anyhow::ensure!(patch==json!({}),"请单独提交插件选项");
                return s.configure_plugin(args.revision.as_deref().unwrap_or_default(),&json!(options),args.preview,true);
            }
            s.change(patch,true,args.preview,args.revision.as_deref())
        })
    }
    pub fn project_sdk(&self, section: Section) -> Reply {
        let part = section.part.as_deref().unwrap_or("overview");
        if matches!(section.kind, Kind::Plugin) {
            return self.run("enabled", |s| s.plugin_sdk(part));
        }
        if matches!(section.kind, Kind::Ui) {
            return self.ui_sdk(part);
        }
        if part == "guide" {
            return self.run("enabled", |_| {
                Ok(json!({"authoring":include_str!("../../rime/SDK.md")}))
            });
        }
        anyhow::ensure!(part == "overview", "unknown_part");
        self.run("enabled",|s| Ok(json!({
            "installed":s.rime_inventory()?,"parts":["guide"],
            "workflow":"Get revision from project_list or project_read. Call project_apply once with revision and the complete rime source to deploy. Set activate=true to select it. Updating the active ID takes effect automatically. On conflict, read the latest version before editing. undo_last reverses the last edit.",
            "yaml":"Overlay a bundled template with nested YAML. Maps merge, arrays replace, use key/+ to append. standalone takes a full expanded schema. Use __include: part_name:/section with rime.fragments. No external paths, anchors, tags or native modules. The host sets schema_id, name, prism and read-only variants. Use packaged dictionaries or supply dict_yaml with a YAML header, ... line and tab-separated entries. No external imports.",
            "capabilities":"Bundled templates declare inkflow/capabilities: [mixed, learning]. Standalone schemas default to neither. Declare only switches the scheme honors. inkflow/mixed_components must reference registered component tags removed when mixed is off. Replace inherited tags when replacing engine stages. capabilities.output_script indicates whether InkFlow controls simplified/traditional output. Persistent learning needs both the declaration and the user preference. Lua components can read inkflow/mixed and inkflow/learning via env.engine.schema.config:get_bool. project_list reports capabilities for the effective scheme and for each personal item.",
            "learning":"The same ID retains learning across presentation, ranking and Lua edits. A different base, dictionary configuration, dict_yaml, alphabet or spelling algebra isolates learning. Use a new ID for Lua changes that redefine codes.",
            "output":"Rime OpenCC handles conversion. Set inkflow/output_script to rime to own the entire output filter chain.",
            "keys":"Rime owns the menu, highlight, selection and page navigation. Platform shortcuts send engine actions.",
            "tools":"inkflow/tools entries bind existing tool shortcuts to prefix or path (optional translator component guard). For additional operations use inkflow.actions.",
            "lua":"Use lua_translator@*user_name, lua_filter@*user_name, lua_processor@*user_name or lua_segmentor@*user_name. Return a function or component table. require only loads your own modules. No io, debug, package, filesystem or process API. Treat scripts as trusted code. Private fields skip personal schemes.",
            "rime":{"id":"greeting","name":"问候","base":"quanpin","yaml":"engine:\n  translators/+: [\"lua_translator@*user_hello\"]\n","lua":{"user_hello":"return function(input, seg, env) if input == 'greet' then local c = Candidate('hello', seg.start, seg._end, '你好呀', '') c.quality = 100 yield(c) end end"}}
        })))
    }
    pub fn project_list(&self) -> Reply {
        self.run("enabled", |s| {
            let mut result = s.programs()?;
            result["plugins"] = s.plugins()?;
            if s.require("themes").is_ok() {
                let _guard = s.lock()?;
                let list = s
                    .theme_list()
                    .into_iter()
                    .map(|(id, name)| json!({"id":id,"name":name}))
                    .collect::<Vec<_>>();
                result["ui"] = json!({"active":s.current()?,"items":list});
            }
            Ok(result)
        })
    }
    pub fn project_read(&self, arg: Read) -> Reply {
        if matches!(arg.kind, Kind::Plugin) {
            return self.run("enabled", move |s| {
                anyhow::ensure!(arg.version.is_none(), "插件只提供当前源码");
                s.plugin_read(arg.id.as_deref(), arg.include_assets)
            });
        }
        if matches!(arg.kind, Kind::Ui) {
            return self.read_ui(arg);
        }
        self.run("enabled", move |s| {
            let id = arg.id.ok_or_else(|| anyhow::anyhow!("缺少方案 ID"))?;
            s.program_read(&id, arg.version.as_deref())
        })
    }
    pub fn project_package(&self, p: Package) -> Reply {
        self.run("enabled", move |s| {
            if p.operation == "fetch" {
                return s.fetch(
                    p.url
                        .as_deref()
                        .ok_or_else(|| anyhow::anyhow!("missing_url"))?,
                    p.sha256
                        .as_deref()
                        .ok_or_else(|| anyhow::anyhow!("missing_digest"))?,
                    p.size.ok_or_else(|| anyhow::anyhow!("missing_size"))?,
                );
            }
            if p.operation == "upload" {
                return s.upload(
                    p.upload_id.as_deref(),
                    p.offset,
                    p.size,
                    p.sha256.as_deref(),
                    p.data.as_deref(),
                );
            }
            let name = p
                .file
                .as_deref()
                .ok_or_else(|| anyhow::anyhow!("missing_file"))?;
            s.package(
                &p.operation,
                name,
                p.id.as_deref(),
                p.revision.as_deref(),
                p.activate,
                None,
            )
        })
    }
    pub fn local_package(&self, p: Package, path: &str) -> Reply {
        self.run("enabled", move |s| {
            anyhow::ensure!(p.file.is_none(), "duplicate_file");
            s.package(
                &p.operation,
                path,
                p.id.as_deref(),
                p.revision.as_deref(),
                p.activate,
                Some(std::path::Path::new(path)),
            )
        })
    }
    pub fn project_apply(&self, arg: Project) -> Reply {
        self.run("enabled", move |s| {
            if let Some(plugins) = arg.plugins {
                anyhow::ensure!(arg.ui.is_none() && arg.rime.is_none(), "插件独立发布");
                return s.change_plugins(
                    plugins
                        .into_iter()
                        .map(|p| V::Object(p.into_iter().collect()))
                        .collect(),
                    arg.activate,
                    None,
                    arg.revision.as_deref().unwrap_or_default(),
                    arg.shortcuts.map(|v| json!(v)),
                );
            }
            let mut linked = json!({});
            if let Some(d) = arg.ui {
                s.require("themes")?;
                let files = themes::unpack(
                    &V::Object(d.manifest.into_iter().collect()),
                    serde_json::to_value(d.files)?,
                    serde_json::to_value(d.assets)?,
                )?;
                let files = s.expand_ui(files)?;
                if arg.rime.is_none() {
                    anyhow::ensure!(
                        arg.shortcuts.is_none()
                            && arg.revision.is_none()
                            && (!arg.activate || d.theme_id.is_none()),
                        "单独发布界面请只传 ui"
                    );
                    if d.validate_only {
                        return s.theme_preview(&files);
                    }
                    return match (d.theme_id, d.revision) {
                        (Some(id), Some(rev)) => s.update_theme(&id, &rev, files),
                        (None, None) if !arg.activate => s.install_ui(files),
                        (None, None) => s.switch_theme(None, Some(files), true, false),
                        _ => anyhow::bail!("定向修改需要 theme_id 和 revision"),
                    };
                }
                anyhow::ensure!(
                    !d.validate_only && d.theme_id.is_some() == d.revision.is_some(),
                    "联合发布需要完整界面和匹配的版本参数"
                );
                s.check_theme(&files)?;
                linked["theme"] = json!({"id":d.theme_id,"revision":d.revision});
                linked["theme"]["files"] = files;
            }
            if let Some(keys) = arg.shortcuts {
                linked["patch"] = json!({"shortcuts":keys});
            }
            let source = arg
                .rime
                .ok_or_else(|| anyhow::anyhow!("请提供 rime 或 ui"))?;
            let rev = arg
                .revision
                .ok_or_else(|| anyhow::anyhow!("缺少方案目录版本"))?;
            s.apply_program(json!(source), arg.activate, &rev, &linked)
        })
    }
    pub fn project_bind(&self, arg: Binding) -> Reply {
        self.run("applications", move |s| {
            if let Some(id) = arg.plugin_id {
                anyhow::ensure!(
                    arg.scheme.is_none() && arg.theme_id.is_none(),
                    "请单独绑定插件"
                );
                return s.set_plugin(
                    &id,
                    arg.enabled,
                    Some(&arg.application),
                    &arg.revision,
                    true,
                );
            }
            anyhow::ensure!(arg.enabled.is_none(), "请指定 plugin_id");
            s.bind_program(
                &arg.application,
                arg.scheme.as_deref(),
                arg.theme_id.as_deref(),
                &arg.revision,
            )
        })
    }
    pub fn project_select(&self, arg: Selection) -> Reply {
        self.run("enabled", move |s| match arg.kind {
            Kind::Plugin => s.set_plugin(
                &arg.id,
                arg.enabled,
                None,
                arg.revision.as_deref().unwrap_or_default(),
                true,
            ),
            Kind::Ui => {
                s.require("themes")?;
                s.switch_theme(Some(&arg.id), None, true, false)
            }
            Kind::Rime => s.select_program(
                &arg.id,
                arg.revision.as_deref().unwrap_or_default(),
                false,
                true,
            ),
        })
    }
    pub fn project_launch(&self, arg: Launch) -> Reply {
        self.run("themes", move |s| s.launch_ui(&arg.id))
    }
    pub fn project_remove(&self, arg: Removal) -> Reply {
        self.run("enabled", move |s| match arg.kind {
            Kind::Plugin => s.change_plugins(vec![], false, Some(&arg.id), &arg.revision, None),
            Kind::Rime => s.select_program(&arg.id, &arg.revision, true, true),
            Kind::Ui => anyhow::bail!("此操作只支持方案和插件"),
        })
    }
    pub fn pack_scope_test(&self, args: ScopeTest) -> Reply {
        self.run("packs", move |s| {
            s.test_pack_scope(
                &args.name,
                args.proposed,
                &args.applications,
                args.scheme.as_deref(),
            )
        })
    }
    pub fn undo_last(&self) -> Reply {
        self.run("enabled", |s| s.undo(true))
    }
    pub fn diagnostics_read(&self) -> Reply {
        self.run("diagnostics", |s| {
            let mut report =
                health::summary().unwrap_or_else(|_| json!({"hostError":"host_unavailable"}));
            report["panelMemorySample"] = inkflow_services::memory_sample(&s.home, "panel");
            report["plugin"] = s
                .plugin_diagnostics()
                .unwrap_or_else(|_| json!({"error":"catalog_invalid"}));
            Ok(report)
        })
    }
}
impl Operations {
    fn ui_sdk(&self, part: &str) -> Reply {
        self.run("themes", |s| {
            let file = match part {
                "overview" => None,
                "fonts" => return Ok(json!({"families":rune::text::installed_families().iter()
                    .map(|f|json!({"name":f.name(),"weights":f.weights(),"mono":f.monospace()})).collect::<Vec<_>>()})),
                "guide" => Some("README.md"),
                "types" => Some("types.d.ts"),
                "sdk" => Some("sdk.tsx"),
                "graphics" => Some("graphics.ts"),
                "example" => Some("example.tsx.txt"),
                "native" => return Ok(themes::native_example()),
                "shader" => return Ok(json!({
                    "shader_example":serde_json::from_str::<V>(include_str!("../../../sdk/shader.json"))?,
                    "shader_prelude":rune::ELEMENT_SHADER_PRELUDE_WGSL})),
                _ => anyhow::bail!("unknown_part"),
            };
            if let Some(name) = file {
                return Ok(json!({(name):read(&s.root.join("sdk").join(name),256000)?}));
            }
            let mut v = json!({"parts":["guide","types","sdk","graphics","example","native","shader","fonts"]});
            v["api"]=json!(themes::panel::THEME_API);
            v["capabilities"]=json!({"runtime":"Rune + PsychoScript","components":"types.d.ts",
                "typography":{"node":"imeText","parts":["preedit","candidate","number","comment"],
                    "styles":["preeditStyle","manifest","numberStyle","commentStyle"],
                    "system":"project_sdk(kind=ui,part=fonts)","formats":["ttf","otf","ttc","woff2"],
                    "upload":"project_package upload then ui.assets[filename]={sha256,size}, manifest.assets and fontFamily=asset:filename"},
                "element_shader":{"node":"imeShader","language":"WGSL","stage":"fragment",
                    "source":"ui.files[filename.wgsl]","entry_point":"fs_main","textures":"ui.assets",
                    "prelude":"shader_prelude is injected by Rune. Do not copy into source.",
                    "surfaces":["panel","native windows"],"cpu":"unshaded",
                    "validate_only":"WGSL validation and CPU thumbnail without GPU effects"},
                "pointer":["press","hover","drag","scroll","secondary","middle"],
                "ime":["select","commit","page","cancel","dispatch"],"services":"services.call(id, body)",
                "surface":"candidate panel and native windows","nativeWindows":themes::window_capabilities(),"events":["frame","input","close","key","windowEvent"],"candidate_panel":"Fcitx5 with GNOME or Windows TSF","launch":"project_launch"});
            v["limits"]=json!({"manifest_bytes":crate::assets::MANIFEST_BYTES,
                "total_source_bytes":crate::assets::TOTAL_BYTES,
                "shader_uniform_floats":rune::MAX_SHADER_UNIFORM_FLOATS,
                "shader_textures":rune::MAX_SHADER_TEXTURES,
                "width":themes::panel::W,"height":themes::panel::H,
                "hit_bands":themes::panel::BANDS,"keyboard_shortcuts":themes::panel::MAX_SHORTCUTS,
                "asset_bytes":crate::assets::MAX_BYTES,"font_bytes":crate::assets::FONT_BYTES,"max_fps":themes::panel::MAX_FPS,
                "max_font_size":themes::panel::FONT_MAX,"service_bytes":themes::panel::SERVICE_BYTES,
                "package_bytes":crate::assets::PACKAGE_LIMIT,
                "page_size":themes::panel::MAX_CANDIDATES,"command_bytes":themes::panel::COMMAND_BYTES});
            Ok(v)
        })
    }
    fn read_ui(&self, arg: Read) -> Reply {
        self.run("themes", move |s| {
            let _guard = s.lock()?;
            s.require("themes")?;
            let id = match arg.id {
                Some(id) => id,
                None => s.current()?,
            };
            let current = s.files(&id)?;
            let current_revision = themes::revision(&id, &current)["revision"].clone();
            let mut versions = vec![current_revision.clone()];
            let mut selected = current;
            if let Some(wanted) = &arg.version
                && current_revision != *wanted
            {
                selected = V::Null;
            }
            for entry in s.history()?.iter().rev() {
                let previous = if entry["theme_edit"] == true && entry["after"]["id"] == id {
                    &entry["before"]["files"]
                } else if entry["linked"]["theme"]["after"]["id"] == id {
                    &entry["linked"]["theme"]["previous"]
                } else {
                    continue;
                };
                if !previous.is_object() {
                    continue;
                }
                let stamp = themes::snapshot_revision(previous);
                if arg.version.as_ref().is_some_and(|v| stamp == *v) {
                    selected = previous.clone();
                }
                if !versions.contains(&stamp) {
                    versions.push(stamp);
                }
            }
            anyhow::ensure!(selected.is_object(), "找不到主题版本");
            if arg.include_assets {
                selected = s.expand_ui(selected)?;
            } else {
                selected.as_object_mut().unwrap().remove("$revision");
                s.compact_ui(&mut selected)?;
            }
            let mut result = themes::bundle(selected);
            result["theme_id"] = json!(id);
            result["version"] = arg
                .version
                .map(V::String)
                .unwrap_or_else(|| current_revision.clone());
            result["versions"] = json!(versions);
            result["revision"] = current_revision;
            Ok(result)
        })
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Empty {}
macro_rules! operations {
    ($($name:ident $($arg:ty)?),* $(,)?) => {
        pub const NAMES:&[&str]=&[$(stringify!($name)),*];
        impl Operations {
            pub fn schema(name:&str)->Reply{
                match name {
                    $(stringify!($name)=> Ok(json!(schemars::schema_for!(operations!(@ty $($arg)?)))),)*
                    _=>anyhow::bail!("unknown_operation")
                }
            }
            pub fn dispatch(&self,name:&str,args:V)->Reply {
                match name {
                    $(stringify!($name)=>operations!(@go self,$name,args $(,$arg)?),)*
                    _=>anyhow::bail!("unknown_operation")
                }
            }
        }
    };
    (@ty $arg:ty)=>{$arg};
    (@ty)=>{Empty};
    (@go $s:ident,$method:ident,$v:ident,$arg:ty)=>{$s.$method(serde_json::from_value::<$arg>($v)?)};
    (@go $s:ident,$method:ident,$v:ident)=>{{serde_json::from_value::<Empty>($v)?; $s.$method()}};
}
operations! {
    config_describe ,
    config_export ,
    config_apply Edit,
    project_sdk Section,
    project_list ,
    project_read Read,
    project_package Package,
    project_apply Project,
    project_bind Binding,
    project_select Selection,
    project_launch Launch,
    project_remove Removal,
    pack_scope_test ScopeTest,
    undo_last ,
    diagnostics_read ,
}
