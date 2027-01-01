//! From text of any length to the token ids the model speaks in one go.

mod phonemes;
mod phrasing;
mod rules;
mod split;
mod tables;
mod tokens;

use std::collections::HashMap;
use std::path::Path;

use sea_g2p_rs::g2p::G2PEngine;
use sea_g2p_rs::lang::vi::Normalizer;

use crate::Result;
pub use split::Part;
use tables::Tables;

pub struct Frontend {
    g2p: G2PEngine,
    normalizer: Normalizer,
    tables: Tables,
    vocab: HashMap<String, i64>,
    patterns: phonemes::Patterns,
    token_patterns: tokens::TokenPatterns,
    split_patterns: split::SplitPatterns,
    rules: rules::Rules,
}

impl Frontend {
    pub fn load(assets: &Path) -> Result<Self> {
        let dictionary = assets.join("sea_g2p.bin");
        let dictionary = dictionary
            .to_str()
            .ok_or("the assets path is not valid Unicode")?;
        let tables = Tables::built_in()?;
        let vocab = serde_json::from_str(&std::fs::read_to_string(assets.join("vocab.json"))?)?;
        Ok(Self {
            g2p: G2PEngine::new(dictionary)?,
            normalizer: Normalizer::new("vi", Some(dictionary)),
            patterns: phonemes::Patterns::new(&tables)?,
            token_patterns: tokens::TokenPatterns::new()?,
            split_patterns: split::SplitPatterns::new()?,
            rules: rules::Rules::load()?,
            tables,
            vocab,
        })
    }
}
