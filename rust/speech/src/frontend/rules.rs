//! ViVut's own reading rules (URLs, "1,5tr", "TP.HCM", scores, ...).
//!
//! They are a large table of regular expressions. Rather than retyping it, the JavaScript version
//! that ViVut generates from its Python source runs unchanged in an embedded QuickJS.

use rquickjs::loader::{BuiltinLoader, BuiltinResolver};
use rquickjs::{CatchResultExt, Context, Function, Module, Runtime};

use crate::Result;

const MODULES: [(&str, &str); 3] = [
    ("rules.js", include_str!("../../js/rules.js")),
    ("python.js", include_str!("../../js/python.js")),
    ("letters.js", include_str!("../../js/letters.js")),
];
const ENTRY: &str = "import { expand, repair } from 'rules.js';
globalThis.expand = expand;
globalThis.repair = repair;";

pub struct Rules {
    context: Context,
}

impl Rules {
    pub fn load() -> Result<Self> {
        let runtime = Runtime::new()?;
        let mut resolver = BuiltinResolver::default();
        let mut loader = BuiltinLoader::default();
        for (name, source) in MODULES {
            resolver.add_module(name);
            loader.add_module(name, source);
        }
        runtime.set_loader(resolver, loader);
        let context = Context::full(&runtime)?;
        context.with(|ctx| {
            Module::evaluate(ctx.clone(), "entry", ENTRY)
                .and_then(|promise| promise.finish::<()>())
                .catch(&ctx)
                .map_err(|error| format!("cannot load the reading rules: {error}"))
        })?;
        Ok(Self { context })
    }

    /// Put everything that is not a plain word into words.
    pub fn expand(&self, text: &str) -> String {
        self.call("expand", (text,))
            .unwrap_or_else(|| text.to_string())
    }

    /// Correct what sea-g2p made of `text`.
    pub fn repair(&self, text: &str, normalized: String) -> String {
        self.call("repair", (text, normalized.as_str()))
            .unwrap_or(normalized)
    }

    /// `None` if the rule fails: the text is then read without it rather than not at all.
    fn call<'a, A>(&self, name: &str, args: A) -> Option<String>
    where
        A: for<'js> rquickjs::function::IntoArgs<'js> + 'a,
    {
        self.context.with(|ctx| {
            let result = ctx
                .globals()
                .get::<_, Function>(name)
                .and_then(|function| function.call::<_, String>(args))
                .catch(&ctx);
            result
                .map_err(|error| eprintln!("reading rule `{name}` failed: {error}"))
                .ok()
        })
    }
}
