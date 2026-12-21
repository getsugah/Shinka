// GGUF v2/v3 little-endian. Skip large tokenizer tables without allocating them.
use super::Result;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{BufReader, Read, Seek},
    path::Path,
};
struct Reader(BufReader<File>, u64);
impl Reader {
    fn number(&mut self, n: usize) -> Result<u64> {
        let mut b = [0; 8];
        self.0.read_exact(&mut b[..n])?;
        Ok(u64::from_le_bytes(b))
    }
    fn string(&mut self) -> Result<String> {
        let n = self.number(8)?;
        if n > 65536 {
            return Err("chaîne GGUF trop longue".into());
        }
        let mut b = vec![0; n as usize];
        self.0.read_exact(&mut b)?;
        Ok(String::from_utf8(b)?)
    }
    fn skip(&mut self, n: u64) -> Result<()> {
        if n > self.1.saturating_sub(self.0.stream_position()?) {
            return Err("GGUF tronqué".into());
        }
        self.0.seek_relative(n as i64)?;
        Ok(())
    }
    fn value(&mut self, t: u64, keep: bool) -> Result<Value> {
        match t {
            8 if keep => return Ok(json!(self.string()?)),
            8 => {
                let n = self.number(8)?;
                self.skip(n)?
            }
            9 => {
                let kind = self.number(4)?;
                let n = self.number(8)?;
                if n > 4_000_000 {
                    return Err("table GGUF trop grande".into());
                }
                if kind == 8 {
                    for _ in 0..n {
                        let len = self.number(8)?;
                        self.skip(len)?
                    }
                } else {
                    self.skip(width(kind)? * n)?
                }
            }
            _ if keep && matches!(t, 0 | 2 | 4 | 5 | 10) => {
                return Ok(json!(self.number(width(t)? as usize)?))
            }
            _ => self.skip(width(t)?)?,
        }
        Ok(Value::Null)
    }
}
fn width(t: u64) -> Result<u64> {
    Ok(match t {
        0 | 1 | 7 => 1,
        2 | 3 => 2,
        4..=6 => 4,
        10..=12 => 8,
        _ => return Err("type GGUF inconnu ou imbriqué".into()),
    })
}
fn header(path: &Path) -> Result<(Reader, u64, u64, Map<String, Value>)> {
    let file = File::open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err("fichier ordinaire requis".into());
    }
    let mut r = Reader(BufReader::new(file), meta.len());
    if r.number(4)? != u32::from_le_bytes(*b"GGUF") as u64 {
        return Err("signature GGUF absente".into());
    }
    let version = r.number(4)?;
    if !matches!(version, 2 | 3) {
        return Err("version GGUF non prise en charge".into());
    }
    let tensors = r.number(8)?;
    let count = r.number(8)?;
    if count > 65536 || tensors > 200000 {
        return Err("en-tête GGUF invalide".into());
    }
    let mut fields = Map::new();
    for _ in 0..count {
        let key = r.string()?;
        let kind = r.number(4)?;
        let keep = matches!(
            key.as_str(),
            "general.architecture"
                | "general.alignment"
                | "split.no"
                | "split.count"
                | "split.tensors.count"
                | "general.name"
                | "general.file_type"
                | "general.quantization_version"
                | "tokenizer.ggml.model"
        ) || [
            ".context_length",
            ".block_count",
            ".expert_count",
            ".expert_used_count",
            ".embedding_length",
            ".attention.head_count",
            ".attention.head_count_kv",
            ".attention.key_length",
            ".attention.value_length",
        ]
        .iter()
        .any(|s| key.ends_with(s));
        let v = r.value(kind, keep)?;
        if keep && (fields.len() >= 64 || fields.insert(key, v).is_some()) {
            return Err("métadonnées ambiguës".into());
        }
    }
    Ok((r, version, tensors, fields))
}
use std::{
    collections::{BTreeMap, HashSet},
    path::PathBuf,
};

fn parts(path: &Path) -> Result<Vec<PathBuf>> {
    let path = path.canonicalize()?;
    let Some(stem) = path
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.strip_suffix(".gguf"))
    else {
        return Ok(vec![path]);
    };
    if let Some((prefix, total)) = stem.rsplit_once("-of-") {
        if let Some((root, index)) = prefix.rsplit_once('-') {
            if total.len() == 5
                && index.len() == 5
                && total
                    .bytes()
                    .chain(index.bytes())
                    .all(|b| b.is_ascii_digit())
            {
                let n = total.parse::<usize>()?;
                if !(1..=1024).contains(&n) || !(1..=n).contains(&index.parse()?) {
                    return Err("numérotation GGUF invalide".into());
                }
                return (1..=n)
                    .map(|i| {
                        let file = path.with_file_name(format!("{root}-{i:05}-of-{total}.gguf"));
                        if !file.is_file() {
                            return Err(format!("fragment absent : {}", file.display()).into());
                        }
                        Ok(file)
                    })
                    .collect();
            }
        }
    }
    Ok(vec![path])
}
pub fn entry(metadata: &Value) -> Result<PathBuf> {
    Ok(PathBuf::from(
        metadata["path"].as_str().ok_or("chemin non UTF-8")?,
    ))
}

#[derive(Default)]
struct Inventory {
    names: HashSet<String>,
    layers: BTreeMap<u32, [u64; 2]>,
    expert_count: u64,
    output: u64,
    types: BTreeMap<u64, u64>,
}
impl Inventory {
    fn read(&mut self, r: &mut Reader, count: u64, alignment: u64) -> Result<()> {
        if !alignment.is_power_of_two()
            || alignment > 65536
            || self.names.len() as u64 + count > 200000
        {
            return Err("table de tenseurs invalide".into());
        }
        let mut descriptors = Vec::new();
        for _ in 0..count {
            let name = r.string()?;
            let dims = r.number(4)?;
            if name.len() > 256 || !(1..=4).contains(&dims) {
                return Err("descripteur GGUF invalide".into());
            }
            for _ in 0..dims {
                if r.number(8)? == 0 {
                    return Err("dimension nulle".into());
                }
            }
            *self.types.entry(r.number(4)?).or_default() += 1;
            let offset = r.number(8)?;
            let block = name
                .strip_prefix("blk.")
                .and_then(|n| n.split_once('.'))
                .and_then(|(i, _)| i.parse::<u32>().ok());
            let expert = name.contains("_exps.") || name.contains(".experts.");
            let output = name.starts_with("output.");
            if !self.names.insert(name) {
                return Err("tenseur dupliqué".into());
            }
            descriptors.push((offset, block, expert, output));
        }
        if count == 0 {
            return Ok(());
        }
        descriptors.sort_unstable_by_key(|t| t.0);
        let mut end =
            r.1.checked_sub(r.0.stream_position()?.next_multiple_of(alignment))
                .ok_or("données absentes")?;
        for (offset, block, expert, output) in descriptors.into_iter().rev() {
            if offset >= end || offset % alignment != 0 {
                return Err("offset de tenseur invalide".into());
            }
            let bytes = end - offset;
            if let Some(i) = block {
                self.layers.entry(i).or_default()[usize::from(expert)] += bytes
            }
            if output {
                self.output += bytes
            }
            if expert {
                self.expert_count += 1
            }
            end = offset;
        }
        Ok(())
    }
}

pub fn inspect(path: &Path, hash: bool) -> Result<Value> {
    let paths = parts(path)?;
    let mut inventory = Inventory::default();
    let mut fields = Map::new();
    let mut shards = vec![];
    let mut bytes = 0u64;
    let mut version = 0;
    let mut combined = Sha256::new();
    for (i, file) in paths.iter().enumerate() {
        let (mut r, v, count, meta) = header(file)?;
        if (paths.len() > 1 || meta.contains_key("split.count") || meta.contains_key("split.no"))
            && (meta.get("split.no") != Some(&json!(i))
                || meta.get("split.count") != Some(&json!(paths.len()))
                || meta
                    .get("split.tensors.count")
                    .and_then(Value::as_u64)
                    .is_none())
        {
            return Err(format!("fragment incohérent : {}", file.display()).into());
        }
        if i == 0 {
            fields = meta.clone();
            version = v
        } else if v != version
            || meta.get("split.tensors.count") != fields.get("split.tensors.count")
            || meta.iter().any(|(key, value)| {
                key != "split.no" && fields.get(key).is_some_and(|x| x != value)
            })
        {
            return Err("fragments incompatibles".into());
        }
        bytes = bytes.checked_add(r.1).ok_or("taille excessive")?;
        inventory.read(
            &mut r,
            count,
            fields
                .get("general.alignment")
                .and_then(Value::as_u64)
                .unwrap_or(32),
        )?;
        let mut shard = json!({"path":file,"bytes":r.1,"tensor_count":count});
        if hash {
            r.0.rewind()?;
            let mut h = Sha256::new();
            if std::io::copy(&mut r.0, &mut h)? != r.1 {
                return Err("fragment modifié".into());
            }
            let digest = h.finalize();
            combined.update(digest);
            shard["sha256"] = json!(format!("{digest:x}"));
        }
        shards.push(shard);
    }
    let n = inventory.names.len();
    if n == 0
        || fields.get("split.tensors.count").is_some_and(|x| x != n)
        || !fields
            .get("general.architecture")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.is_empty())
    {
        return Err("architecture ou total de tenseurs invalide".into());
    }
    let mut out = json!({"path":paths[0],"bytes":bytes,"gguf_version":version,"tensor_count":n,"metadata":fields,"shards":shards,
"tensor_types":inventory.types,"expert_tensor_count":inventory.expert_count,"layer_bytes":inventory.layers,"output_bytes":inventory.output});
    if hash {
        out["sha256"] = if paths.len() == 1 {
            out["shards"][0]["sha256"].clone()
        } else {
            json!(format!("{:x}", combined.finalize()))
        };
    }
    out["mtp"] = json!(inventory.names.iter().any(|n| n.contains(".nextn.")));
    Ok(out)
}

/// Quantization written in the file name, else the one declared by the file.
pub fn quantization(path: &Path, file_type: Option<u64>) -> Option<String> {
    let stem = path.file_stem()?.to_str()?;
    let words: Vec<_> = stem.split(['-', '.']).collect();
    let known = |w: &str| {
        let w = w.to_ascii_uppercase();
        matches!(w.as_str(), "F16" | "BF16" | "F32" | "MXFP4")
            || ["IQ", "TQ", "Q"].iter().any(|p| {
                w.strip_prefix(p)
                    .is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()))
            })
    };
    if let Some(i) = words.iter().rposition(|w| known(w)) {
        let dynamic = i > 0 && words[i - 1].eq_ignore_ascii_case("UD");
        return Some(format!("{}{}", if dynamic { "UD-" } else { "" }, words[i]));
    }
    Some(
        match file_type? {
            0 => "F32",
            1 => "F16",
            2 => "Q4_0",
            3 => "Q4_1",
            7 => "Q8_0",
            8 => "Q5_0",
            9 => "Q5_1",
            10 => "Q2_K",
            11 => "Q3_K_S",
            12 => "Q3_K_M",
            13 => "Q3_K_L",
            14 => "Q4_K_S",
            15 => "Q4_K_M",
            16 => "Q5_K_S",
            17 => "Q5_K_M",
            18 => "Q6_K",
            19 => "IQ2_XXS",
            20 => "IQ2_XS",
            21 => "Q2_K_S",
            22 => "IQ3_XS",
            23 => "IQ3_XXS",
            24 => "IQ1_S",
            25 => "IQ4_NL",
            26 => "IQ3_S",
            27 => "IQ3_M",
            28 => "IQ2_S",
            29 => "IQ2_M",
            30 => "IQ4_XS",
            31 => "IQ1_M",
            32 => "BF16",
            36 => "TQ1_0",
            37 => "TQ2_0",
            38 => "MXFP4",
            _ => return None,
        }
        .into(),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_the_quantization() {
        let q = |name: &str, kind| quantization(Path::new(name), kind);
        assert_eq!(
            q("Qwen4-35B-A3B-UD-IQ3_XXS-00001-of-00002.gguf", Some(23)).unwrap(),
            "UD-IQ3_XXS"
        );
        assert_eq!(q("gpt-oss-20b-mxfp4.gguf", None).unwrap(), "mxfp4");
        assert_eq!(q("Qwen3.8-27B.gguf", Some(15)).unwrap(), "Q4_K_M");
        assert!(q("stories.gguf", None).is_none());
    }
    #[test]
    fn scalar_sizes() {
        assert_eq!(width(6).unwrap(), 4);
        assert_eq!(width(12).unwrap(), 8);
        assert!(width(9).is_err());
        assert!(width(u64::MAX).is_err());
    }
}

#[cfg(test)]
mod split_tests {
    use super::*;
    #[test]
    #[ignore = "local GGUF header samples with original lengths"]
    fn header_samples() {
        let dir = std::env::var("SHINKA_HEADERS").unwrap();
        for q in ["UD-IQ3_XXS", "UD-Q4_K_M"] {
            let files: Value =
                serde_json::from_slice(&std::fs::read(format!("{dir}/{q}.json")).unwrap()).unwrap();
            let tmp = tempfile::tempdir().unwrap();
            let mut entry = PathBuf::new();
            for (i, f) in files.as_array().unwrap().iter().enumerate() {
                entry = tmp
                    .path()
                    .join(Path::new(f["path"].as_str().unwrap()).file_name().unwrap());
                std::fs::copy(format!("{dir}/{q}{i}.header"), &entry).unwrap();
                File::options()
                    .write(true)
                    .open(&entry)
                    .unwrap()
                    .set_len(f["size"].as_u64().unwrap())
                    .unwrap();
            }
            let result = inspect(&entry, false).unwrap();
            assert_eq!(result["metadata"]["general.architecture"], "qwen4exp");
            assert!(result["expert_tensor_count"].as_u64().unwrap() > 0);
            println!(
                "{q} {} {} {} {}",
                result["tensor_count"],
                result["expert_tensor_count"],
                result["layer_bytes"]["40"],
                result["output_bytes"]
            );
        }
    }
}
