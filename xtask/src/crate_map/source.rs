//! A library's source read as data (#178): its module tree, the items each module names, and the
//! workspace paths each module and item refers to. Nothing is built or expanded.
//!
//! shortcut: macros are not expanded (paths inside macro calls are not seen), glob imports bring no
//! names, a re-export is followed one level only (in `Library::resolve`), `use` inside a body is a
//! reference but not an import, and `#[cfg]` other than `cfg(test)` is ignored; upgrade to
//! rust-analyzer's crates if the map must be exact.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use syn::visit::Visit;
use syn::{Item, UseTree, Visibility};

/// A path inside a crate, without the crate's name.
pub type Segs = Vec<String>;

#[derive(Default)]
pub struct Module {
    /// The defining file, relative to the workspace root.
    pub file: String,
    /// Reachable from the crate root through `pub mod` only.
    pub public: bool,
    /// Public items: `pub` fn, struct, enum, trait, type, const, static, and `pub use` names.
    items: BTreeSet<String>,
    /// Every name the module defines, public or not, for paths relative to it.
    names: BTreeSet<String>,
    /// Names brought in by `use`, as (library, path).
    aliases: BTreeMap<String, (String, Segs)>,
    /// What each item refers to: (the item's name, or none for the module's own `use`s, target).
    pub refs: Vec<(Option<String>, (String, Segs))>,
    ast: Vec<Item>,
}

pub struct Library {
    pub name: String,
    pub modules: BTreeMap<Segs, Module>,
}

impl Library {
    /// Reads the library whose root file is `src`; `libs` are the workspace's library names.
    pub fn load(
        name: &str,
        src: &Path,
        root: &Path,
        libs: &BTreeSet<String>,
    ) -> Result<Self, String> {
        let mut modules = BTreeMap::new();
        let ast = parse(src)?;
        read_module(
            &mut modules,
            vec![],
            src,
            ast,
            true,
            src.parent().unwrap(),
            root,
        )?;
        let mut library = Library {
            name: name.into(),
            modules,
        };
        let keys: Vec<Segs> = library.modules.keys().cloned().collect();
        let mut raw = BTreeMap::new();
        for key in &keys {
            let mut uses = vec![];
            for item in &library.modules[key].ast {
                if let Item::Use(u) = item {
                    leaves(&u.tree, vec![], &mut uses);
                }
            }
            raw.insert(key, uses);
        }
        for key in &keys {
            let aliases = raw[key]
                .iter()
                .filter_map(|(segs, bound)| {
                    Some((bound.clone()?, library.absolute(key, segs, libs)?))
                })
                .collect();
            library.modules.get_mut(key).unwrap().aliases = aliases;
        }
        for key in &keys {
            let mut refs = vec![];
            for item in &library.modules[key].ast {
                let owner = match item {
                    Item::Mod(_) => continue,
                    Item::Use(_) => None,
                    _ => owner(item),
                };
                let mut found = Paths(vec![]);
                found.visit_item(item);
                for segs in found.0 {
                    if let Some(target) = library.absolute(key, &segs, libs) {
                        refs.push((owner.clone(), target));
                    }
                }
            }
            library.modules.get_mut(key).unwrap().refs = refs;
        }
        Ok(library)
    }

    /// The file defining `segs` when it is a module or a public item of one.
    pub fn file_of(&self, segs: &[String]) -> Option<&str> {
        if let Some(m) = self.modules.get(segs) {
            return Some(&m.file);
        }
        let (last, parent) = segs.split_last()?;
        let m = self.modules.get(parent)?;
        m.items.contains(last).then_some(&m.file)
    }

    /// Follows one `use` at the module that names `segs[i]`, for the path a re-export stands for.
    pub fn reexport(&self, segs: &[String]) -> Option<(String, Segs)> {
        (0..segs.len()).rev().find_map(|i| {
            let (lib, target) = self.modules.get(&segs[..i])?.aliases.get(&segs[i])?;
            Some((lib.clone(), [target, &segs[i + 1..]].concat()))
        })
    }

    /// `segs`, as written in `module`, as (library, path), if it names something in the workspace.
    fn absolute(
        &self,
        module: &Segs,
        segs: &[String],
        libs: &BTreeSet<String>,
    ) -> Option<(String, Segs)> {
        let (first, rest) = segs.split_first()?;
        let own = |path: Segs| Some((self.name.clone(), path));
        match first.as_str() {
            "crate" => own(rest.to_vec()),
            "self" => own([module, rest].concat()),
            "super" => {
                let mut base = module.clone();
                let mut rest = segs;
                while rest.first().is_some_and(|s| s == "super") {
                    base.pop()?;
                    rest = &rest[1..];
                }
                own([&base, rest].concat())
            }
            _ if libs.contains(first) => Some((first.clone(), rest.to_vec())),
            _ => {
                let m = self.modules.get(module)?;
                if let Some((lib, target)) = m.aliases.get(first) {
                    return Some((lib.clone(), [target, rest].concat()));
                }
                let child = [module, &[first.clone()][..]].concat();
                (m.names.contains(first) || self.modules.contains_key(&child))
                    .then(|| (self.name.clone(), [module, segs].concat()))
            }
        }
    }
}

fn parse(file: &Path) -> Result<Vec<Item>, String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(syn::parse_file(&text)
        .map_err(|e| format!("{}: {e}", file.display()))?
        .items)
}

/// Reads module `segs` defined by `items` in `file`; its `mod x;` children are found in `dir`.
fn read_module(
    modules: &mut BTreeMap<Segs, Module>,
    segs: Segs,
    file: &Path,
    items: Vec<Item>,
    public: bool,
    dir: &Path,
    root: &Path,
) -> Result<(), String> {
    let relative = file.strip_prefix(root).unwrap_or(file);
    let mut module = Module {
        file: relative
            .iter()
            .map(|c| c.to_string_lossy())
            .collect::<Vec<_>>()
            .join("/"),
        public,
        ..Module::default()
    };
    let mut items: Vec<Item> = items.into_iter().filter(|i| !cfg_test(i)).collect();
    for item in &mut items {
        let is_pub = matches!(visibility(item), Some(Visibility::Public(_)));
        if let Item::Use(u) = item {
            let mut uses = vec![];
            leaves(&u.tree, vec![], &mut uses);
            let bound = uses.into_iter().filter_map(|(_, bound)| bound);
            if is_pub {
                module.items.extend(bound);
            }
            continue;
        }
        let Some(name) = ident(item) else { continue };
        module.names.insert(name.clone());
        let Item::Mod(m) = item else {
            if is_pub && !matches!(item, Item::Impl(_)) {
                module.items.insert(name);
            }
            continue;
        };
        let child = [&segs[..], std::slice::from_ref(&name)].concat();
        let child_public = public && is_pub;
        if let Some((_, content)) = &mut m.content {
            read_module(
                modules,
                child,
                file,
                std::mem::take(content),
                child_public,
                &dir.join(&name),
                root,
            )?;
            continue;
        }
        let at = m
            .attrs
            .iter()
            .find(|a| a.path().is_ident("path"))
            .and_then(|a| match &a.meta {
                syn::Meta::NameValue(nv) => match &nv.value {
                    syn::Expr::Lit(syn::ExprLit {
                        lit: syn::Lit::Str(s),
                        ..
                    }) => Some(s.value()),
                    _ => None,
                },
                _ => None,
            });
        let (child_file, child_dir): (PathBuf, PathBuf) = match at {
            Some(p) => {
                let f = file.parent().unwrap().join(p);
                let d = f.parent().unwrap().to_path_buf();
                (f, d)
            }
            None if dir.join(format!("{name}.rs")).exists() => {
                (dir.join(format!("{name}.rs")), dir.join(&name))
            }
            None => (dir.join(&name).join("mod.rs"), dir.join(&name)),
        };
        let ast = parse(&child_file)?;
        read_module(
            modules,
            child,
            &child_file,
            ast,
            child_public,
            &child_dir,
            root,
        )?;
    }
    module.ast = items;
    modules.insert(segs, module);
    Ok(())
}

fn cfg_test(item: &Item) -> bool {
    let attrs: &[syn::Attribute] = match item {
        Item::Mod(i) => &i.attrs,
        Item::Fn(i) => &i.attrs,
        Item::Use(i) => &i.attrs,
        Item::Impl(i) => &i.attrs,
        Item::Struct(i) => &i.attrs,
        Item::Const(i) => &i.attrs,
        _ => return false,
    };
    attrs.iter().any(|a| match &a.meta {
        syn::Meta::List(l) => l.path.is_ident("cfg") && l.tokens.to_string() == "test",
        _ => false,
    })
}

fn visibility(item: &Item) -> Option<&Visibility> {
    Some(match item {
        Item::Fn(i) => &i.vis,
        Item::Struct(i) => &i.vis,
        Item::Enum(i) => &i.vis,
        Item::Trait(i) => &i.vis,
        Item::Type(i) => &i.vis,
        Item::Const(i) => &i.vis,
        Item::Static(i) => &i.vis,
        Item::Use(i) => &i.vis,
        Item::Mod(i) => &i.vis,
        _ => return None,
    })
}

fn ident(item: &Item) -> Option<String> {
    Some(match item {
        Item::Fn(i) => i.sig.ident.to_string(),
        Item::Struct(i) => i.ident.to_string(),
        Item::Enum(i) => i.ident.to_string(),
        Item::Union(i) => i.ident.to_string(),
        Item::Trait(i) => i.ident.to_string(),
        Item::Type(i) => i.ident.to_string(),
        Item::Const(i) => i.ident.to_string(),
        Item::Static(i) => i.ident.to_string(),
        Item::Mod(i) => i.ident.to_string(),
        _ => return None,
    })
}

/// The item that code belongs to: its own name, or for an `impl` the type it implements.
fn owner(item: &Item) -> Option<String> {
    match item {
        Item::Impl(i) => match &*i.self_ty {
            syn::Type::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()),
            _ => None,
        },
        _ => ident(item),
    }
}

/// Each path a `use` tree names, with the name it binds (none for a glob).
fn leaves(tree: &UseTree, prefix: Segs, out: &mut Vec<(Segs, Option<String>)>) {
    let with = |name: &syn::Ident| [&prefix[..], &[name.to_string()]].concat();
    match tree {
        UseTree::Path(p) => leaves(&p.tree, with(&p.ident), out),
        UseTree::Name(n) if n.ident == "self" => out.push((prefix.clone(), prefix.last().cloned())),
        UseTree::Name(n) => out.push((with(&n.ident), Some(n.ident.to_string()))),
        UseTree::Rename(r) => out.push((with(&r.ident), Some(r.rename.to_string()))),
        UseTree::Glob(_) => out.push((prefix, None)),
        UseTree::Group(g) => g.items.iter().for_each(|t| leaves(t, prefix.clone(), out)),
    }
}

/// Every path written in an item, and every `use` inside it; inline modules are read on their own.
struct Paths(Vec<Segs>);

impl<'ast> Visit<'ast> for Paths {
    fn visit_path(&mut self, path: &'ast syn::Path) {
        self.0
            .push(path.segments.iter().map(|s| s.ident.to_string()).collect());
        syn::visit::visit_path(self, path);
    }
    fn visit_item_use(&mut self, u: &'ast syn::ItemUse) {
        let mut uses = vec![];
        leaves(&u.tree, vec![], &mut uses);
        self.0.extend(uses.into_iter().map(|(segs, _)| segs));
    }
    fn visit_item_mod(&mut self, _: &'ast syn::ItemMod) {}
}
