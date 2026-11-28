use crate::model::{Entity, EntityType};
use cgmath::Vector3;

/// Stable, versioned representation of a scene. `entities` is intentionally
/// independent of runtime physics indices, which are rebuilt after loading.
#[derive(Debug, Clone, PartialEq)]
pub struct MapLayoutData {
    pub schema_version: u32,
    pub name: String,
    pub entities: Vec<MapEntityData>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MapEntityData {
    pub id: u64,
    pub name: String,
    pub kind: String,
    pub tags: Vec<String>,
    pub position: [f32; 3],
    pub rotation: [f32; 3],
    pub scale: [f32; 3],
    pub color: [f32; 4],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MapLayoutError { InvalidJson, UnsupportedVersion(u32), InvalidValue }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapValidationIssue { pub entity_index:Option<usize>, pub field:&'static str, pub message:String }
#[derive(Debug,Clone,PartialEq,Eq)]pub struct MergeReport{pub id_remap:Vec<(u64,u64)>,pub renamed_entities:Vec<(String,String)>}

impl MapLayoutData {
    pub const CURRENT_VERSION: u32 = 1;
    pub const MAX_ENTITIES: usize = 100_000;
    /// Deterministic 64-bit fingerprint for dirty-state checks. This is a
    /// non-cryptographic content hash and is not an integrity signature.
    pub fn fingerprint(&self)->u64{let mut hash=0xcbf29ce484222325u64;for byte in self.to_json().bytes(){hash^=byte as u64;hash=hash.wrapping_mul(0x100000001b3);}hash}
    pub fn has_same_content(&self,other:&Self)->bool{self.fingerprint()==other.fingerprint()}
    /// Repair duplicate entity IDs deterministically while preserving the first
    /// occurrence, returning the number of IDs reassigned.
    pub fn repair_duplicate_ids(&mut self)->usize{let mut used=std::collections::HashSet::with_capacity(self.entities.len());let mut next=self.entities.iter().map(|e|e.id).max().unwrap_or(0).saturating_add(1);let mut repaired=0;for entity in &mut self.entities{if !used.insert(entity.id){while used.contains(&next){next=next.saturating_add(1);}entity.id=next;used.insert(next);next=next.saturating_add(1);repaired+=1;}}repaired}
    pub fn merge_entities(&mut self,incoming:impl IntoIterator<Item=MapEntityData>)->MergeReport{let mut report=MergeReport{id_remap:Vec::new(),renamed_entities:Vec::new()};let mut ids:std::collections::HashSet<u64>=self.entities.iter().map(|e|e.id).collect();let mut names:std::collections::HashSet<String>=self.entities.iter().map(|e|e.name.to_lowercase()).collect();let mut next_id=self.entities.iter().map(|e|e.id).max().unwrap_or(0).saturating_add(1);for mut entity in incoming{let original_id=entity.id;if ids.contains(&entity.id){while ids.contains(&next_id){next_id=next_id.saturating_add(1);}entity.id=next_id;next_id=next_id.saturating_add(1);report.id_remap.push((original_id,entity.id));}ids.insert(entity.id);let original_name=entity.name.clone();if names.contains(&entity.name.to_lowercase()){let mut suffix=2;loop{let candidate=format!("{}_{}",original_name,suffix);if names.insert(candidate.to_lowercase()){entity.name=candidate.clone();report.renamed_entities.push((original_name,candidate));break}suffix+=1;}}else{names.insert(entity.name.to_lowercase());}self.entities.push(entity);}report}
    pub fn from_entities(name: impl Into<String>, entities: &[Entity]) -> Self {
        Self { schema_version: Self::CURRENT_VERSION, name: name.into(), entities: entities.iter().enumerate().map(|(index,e)| MapEntityData {
            id: index as u64, name: e.name.clone(), kind: match e.entity_type { EntityType::Standard => "standard", EntityType::DestructibleCrate => "crate", EntityType::WaterBottle => "water_bottle", EntityType::WaterPlane => "water_plane", EntityType::RagdollBone => "ragdoll_bone", EntityType::Structure => "structure" }.into(), tags: Vec::new(),
            position: e.position.into(), rotation: e.rotation.into(), scale: e.scale.into(), color: e.color,
        }).collect() }
    }
    /// Serialize runtime entities to the versioned JSON layout representation.
    pub fn save_json(name: impl Into<String>, entities: &[Entity]) -> String {
        Self::from_entities(name, entities).to_json()
    }
    /// Parse a layout document and rebuild runtime entities without carrying
    /// transient physics body indices into the loaded scene.
    pub fn load_json(input: &str) -> Result<(String, Vec<Entity>), MapLayoutError> {
        let data = Self::from_json(input)?.migrate_to_current()?;
        let name = data.name.clone();
        Ok((name, data.to_entities()?))
    }
    /// Validate the full document and return every detected issue in stable
    /// entity order, suitable for an editor diagnostics list.
    pub fn validate(&self)->Vec<MapValidationIssue>{
        let mut issues=Vec::new();
        if self.entities.len()>Self::MAX_ENTITIES{issues.push(MapValidationIssue{entity_index:None,field:"entities",message:format!("map has {} entities; maximum is {}",self.entities.len(),Self::MAX_ENTITIES)});}
        if self.schema_version!=Self::CURRENT_VERSION{issues.push(MapValidationIssue{entity_index:None,field:"schema_version",message:format!("unsupported schema version {}; expected {}",self.schema_version,Self::CURRENT_VERSION)});}
        if self.name.trim().is_empty(){issues.push(MapValidationIssue{entity_index:None,field:"name",message:"map name must not be empty".into()});}
        let mut names=std::collections::HashSet::new();let mut ids=std::collections::HashSet::new();
        for (index,e) in self.entities.iter().enumerate(){
            if !ids.insert(e.id){issues.push(MapValidationIssue{entity_index:Some(index),field:"id",message:"entity IDs must be unique".into()});}
            if e.tags.iter().any(|tag|tag.trim().is_empty()||tag.chars().any(char::is_control)){issues.push(MapValidationIssue{entity_index:Some(index),field:"tags",message:"tags must be non-empty and contain no control characters".into()});}
            if e.name.trim().is_empty(){issues.push(MapValidationIssue{entity_index:Some(index),field:"name",message:"entity name must not be empty".into()});}
            if !names.insert(e.name.to_lowercase()){issues.push(MapValidationIssue{entity_index:Some(index),field:"name",message:"entity names must be unique ignoring case".into()});}
            if !matches!(e.kind.as_str(),"standard"|"crate"|"water_bottle"|"water_plane"|"ragdoll_bone"|"structure"){issues.push(MapValidationIssue{entity_index:Some(index),field:"kind",message:format!("unknown entity kind `{}`",e.kind)});}
            for (field,values) in [("position",&e.position[..]),("rotation",&e.rotation[..]),("scale",&e.scale[..]),("color",&e.color[..])]{if values.iter().any(|v|!v.is_finite()){issues.push(MapValidationIssue{entity_index:Some(index),field,message:"values must be finite".into()});}}
            if e.scale.iter().any(|v|!v.is_finite()||*v<=0.0){issues.push(MapValidationIssue{entity_index:Some(index),field:"scale",message:"scale values must be finite and greater than zero".into()});}
            if e.color.iter().any(|v|!v.is_finite()||!(0.0..=1.0).contains(v)){issues.push(MapValidationIssue{entity_index:Some(index),field:"color",message:"color channels must be finite and between zero and one".into()});}
        }
        issues
    }
    pub fn to_entities(&self) -> Result<Vec<Entity>, MapLayoutError> {
        if self.schema_version != Self::CURRENT_VERSION { return Err(MapLayoutError::UnsupportedVersion(self.schema_version)); }
        if !self.validate().is_empty(){return Err(MapLayoutError::InvalidValue);}
        self.entities.iter().map(|e| {
            let kind = match e.kind.as_str() { "standard" => EntityType::Standard, "crate" => EntityType::DestructibleCrate, "water_bottle" => EntityType::WaterBottle, "water_plane" => EntityType::WaterPlane, "ragdoll_bone" => EntityType::RagdollBone, "structure" => EntityType::Structure, _ => return Err(MapLayoutError::InvalidValue) };
            let mut entity = Entity::new_with_type(&e.name, Vector3::from(e.position), Vector3::from(e.scale), e.color, kind);
            entity.rotation = Vector3::from(e.rotation); Ok(entity)
        }).collect()
    }

    /// Emit standards-compliant JSON for the public schema. Parsing is provided
    /// by `from_json` for this exact schema and rejects malformed values.
    pub fn to_json(&self) -> String {
        let mut out = format!("{{\"schema_version\":{},\"name\":{},\"entities\":[", self.schema_version, quote(&self.name));
        for (i,e) in self.entities.iter().enumerate() { if i > 0 { out.push(','); }
            out.push_str(&format!("{{\"id\":{},\"name\":{},\"kind\":{},\"tags\":[{}],\"position\":{},\"rotation\":{},\"scale\":{},\"color\":{}}}", e.id, quote(&e.name), quote(&e.kind), e.tags.iter().map(|tag|quote(tag)).collect::<Vec<_>>().join(","), arr(&e.position), arr(&e.rotation), arr(&e.scale), arr(&e.color)));
        }
        out.push_str("]}"); out
    }

    /// Decode JSON emitted by `to_json`; string escapes and numeric arrays are
    /// handled without introducing a new dependency in the engine crate.
    pub fn from_json(input: &str) -> Result<Self, MapLayoutError> {
        if input.len()>32*1024*1024{return Err(MapLayoutError::InvalidJson);}
        // A deliberately small schema decoder: split at structural delimiters
        // only outside quoted strings, then validate every field and array.
        let fields = object_fields(input.trim()).ok_or(MapLayoutError::InvalidJson)?;
        if fields.len() != 3 { return Err(MapLayoutError::InvalidJson); }
        let schema_version = fields.get("schema_version").and_then(|s| s.parse().ok()).ok_or(MapLayoutError::InvalidJson)?;
        let name = unquote(fields.get("name").ok_or(MapLayoutError::InvalidJson)?).ok_or(MapLayoutError::InvalidJson)?;
        let raw_entities = fields.get("entities").ok_or(MapLayoutError::InvalidJson)?;
        let chunks = array_objects(raw_entities).ok_or(MapLayoutError::InvalidJson)?;
        if chunks.len()>Self::MAX_ENTITIES{return Err(MapLayoutError::InvalidJson);}
        let mut entities = Vec::new();
        for chunk in chunks { let f = object_fields(chunk).ok_or(MapLayoutError::InvalidJson)?;
            if f.len() != 8 { return Err(MapLayoutError::InvalidJson); }
            let raw_tags=f.get("tags").ok_or(MapLayoutError::InvalidJson)?.trim().strip_prefix('[').and_then(|v|v.strip_suffix(']')).ok_or(MapLayoutError::InvalidJson)?;
            let tags=if raw_tags.trim().is_empty(){Vec::new()}else{split_top(raw_tags,',').ok_or(MapLayoutError::InvalidJson)?.into_iter().map(|tag|unquote(tag).ok_or(MapLayoutError::InvalidJson)).collect::<Result<Vec<_>,_>>()?};
            entities.push(MapEntityData { id: f.get("id").and_then(|v|v.parse().ok()).ok_or(MapLayoutError::InvalidJson)?, name: unquote(f.get("name").ok_or(MapLayoutError::InvalidJson)?).ok_or(MapLayoutError::InvalidJson)?, kind: unquote(f.get("kind").ok_or(MapLayoutError::InvalidJson)?).ok_or(MapLayoutError::InvalidJson)?, tags, position: numbers(f.get("position").ok_or(MapLayoutError::InvalidJson)?)?, rotation: numbers(f.get("rotation").ok_or(MapLayoutError::InvalidJson)?)?, scale: numbers(f.get("scale").ok_or(MapLayoutError::InvalidJson)?)?, color: numbers(f.get("color").ok_or(MapLayoutError::InvalidJson)?)? });
        }
        Ok(Self { schema_version, name, entities })
    }
    /// Upgrade older supported documents in memory before entity conversion.
    /// Version 0 is the original unversioned shape; version 1 is current.
    pub fn migrate_to_current(mut self)->Result<Self,MapLayoutError>{match self.schema_version{0=>{self.schema_version=Self::CURRENT_VERSION;Ok(self)},v if v==Self::CURRENT_VERSION=>Ok(self),v=>Err(MapLayoutError::UnsupportedVersion(v))}}
}
fn quote(s:&str)->String { let mut result=String::from("\"");for c in s.chars(){match c{'"'=>result.push_str("\\\""),'\\'=>result.push_str("\\\\"),'\n'=>result.push_str("\\n"),'\r'=>result.push_str("\\r"),'\t'=>result.push_str("\\t"),c if c.is_control()=>result.push_str(&format!("\\u{:04x}",c as u32)),c=>result.push(c)}}result.push('"');result }
fn unquote(s:&str)->Option<String> { let s=s.trim(); if !s.starts_with('"')||!s.ends_with('"'){return None} let inner=s.get(1..s.len().checked_sub(1)?)?; let mut out=String::new(); let mut it=inner.chars(); while let Some(c)=it.next(){ if c=='\\' { match it.next()? { 'n'=>out.push('\n'),'r'=>out.push('\r'),'t'=>out.push('\t'),'b'=>out.push('\u{0008}'),'f'=>out.push('\u{000c}'),'"'=>out.push('"'),'\\'=>out.push('\\'),'u'=>{let first=read_hex(&mut it)?;let scalar=if (0xD800..=0xDBFF).contains(&first){if it.next()?!='\\'||it.next()?!='u'{return None}let second=read_hex(&mut it)?;if !(0xDC00..=0xDFFF).contains(&second){return None}0x10000+((first-0xD800)<<10)+(second-0xDC00)}else if (0xDC00..=0xDFFF).contains(&first){return None}else{first};out.push(char::from_u32(scalar)?);},_=>return None} } else if c.is_control(){return None} else {out.push(c)} } Some(out) }
fn read_hex(it:&mut std::str::Chars<'_>)->Option<u32>{let mut value=0;for _ in 0..4{value=value*16+it.next()?.to_digit(16)?;}Some(value)}
fn arr<const N:usize>(a:&[f32;N])->String { format!("[{}]",a.iter().map(|v|v.to_string()).collect::<Vec<_>>().join(",")) }
fn numbers<const N:usize>(s:&str)->Result<[f32;N],MapLayoutError>{ let t=s.trim().strip_prefix('[').and_then(|x|x.strip_suffix(']')).ok_or(MapLayoutError::InvalidJson)?; let v:Vec<f32>=t.split(',').map(|x|x.trim().parse::<f32>().map_err(|_|MapLayoutError::InvalidJson)).collect::<Result<_,_>>()?; v.try_into().map_err(|_|MapLayoutError::InvalidJson) }
fn object_fields(s:&str)->Option<std::collections::HashMap<String,String>> { let s=s.trim().strip_prefix('{')?.strip_suffix('}')?; let mut map=std::collections::HashMap::new(); for p in split_top(s,',')? { let pair=split_top(p,':')?; if pair.len()!=2{return None} let key=unquote(pair[0])?; if map.insert(key,pair[1].trim().to_string()).is_some(){return None} } Some(map) }
fn split_top(s:&str, delimiter:char)->Option<Vec<&str>> { let mut out=Vec::new();let(mut start,mut depth,mut quoted,mut escaped)=(0,0i32,false,false);for(i,c)in s.char_indices(){if quoted{if escaped{escaped=false}else if c=='\\'{escaped=true}else if c=='"'{quoted=false}}else{match c{'"'=>quoted=true,'['|'{'=>depth+=1,']'|'}'=>{depth-=1;if depth<0{return None}},d if d==delimiter&&depth==0=>{out.push(s[start..i].trim());start=i+1},_=>{}}}} if quoted||depth!=0{return None} if !s[start..].trim().is_empty(){out.push(s[start..].trim())} Some(out) }
fn array_objects(s:&str)->Option<Vec<&str>> { let s=s.trim().strip_prefix('[')?.strip_suffix(']')?.trim(); if s.is_empty(){return Some(Vec::new())} split_top(s,',') }

#[cfg(test)] mod tests { use super::*; use crate::model::Entity;
 #[test] fn json_round_trip_preserves_scene_data(){let mut e=Entity::new("crate \"one\"",Vector3::new(1.0,2.0,3.0),Vector3::new(1.0,2.0,1.0),[0.1,0.2,0.3,1.0]);e.rotation=Vector3::new(10.0,20.0,30.0);let data=MapLayoutData::from_entities("test map",&[e]);let decoded=MapLayoutData::from_json(&data.to_json()).unwrap();assert_eq!(decoded,data);assert_eq!(decoded.to_entities().unwrap().len(),1);}
 #[test] fn empty_map_and_bad_version_are_handled(){let d=MapLayoutData{schema_version:1,name:"empty".into(),entities:vec![]};assert_eq!(MapLayoutData::from_json(&d.to_json()).unwrap(),d);let mut bad=d;bad.schema_version=2;assert_eq!(bad.to_entities(),Err(MapLayoutError::UnsupportedVersion(2)));}
 #[test] fn malformed_and_duplicate_json_keys_are_rejected(){assert_eq!(MapLayoutData::from_json("{\"schema_version\":1,\"schema_version\":1,\"name\":\"x\",\"entities\":[]}"),Err(MapLayoutError::InvalidJson));assert_eq!(MapLayoutData::from_json("{\"schema_version\":1,\"name\":\"x\",\"entities\":[]} trailing"),Err(MapLayoutError::InvalidJson));assert_eq!(unquote("\"\\uD800\""),None);}
 #[test] fn json_strings_round_trip_unicode_and_control_escapes(){let data=MapLayoutData{schema_version:1,name:"Workshop 🙂\n\t".into(),entities:vec![]};assert_eq!(MapLayoutData::from_json(&data.to_json()).unwrap(),data);assert_eq!(unquote("\"\\uD83D\\uDE42\""),Some("🙂".into()));}
 #[test] fn convenience_save_and_load_rebuild_entities(){let e=Entity::new("crate",Vector3::new(1.0,2.0,3.0),Vector3::new(0.5,0.5,0.5),[0.2,0.3,0.4,1.0]);let json=MapLayoutData::save_json("workshop",&[e]);let(name,loaded)=MapLayoutData::load_json(&json).unwrap();assert_eq!(name,"workshop");assert_eq!(loaded.len(),1);assert_eq!(loaded[0].name,"crate");assert!(loaded[0].physics_body_index.is_none());}
 #[test] fn invalid_scene_metadata_and_duplicate_names_are_rejected(){let base=MapEntityData{id:1,name:"same".into(),kind:"standard".into(),tags:vec![],position:[0.0;3],rotation:[0.0;3],scale:[1.0;3],color:[1.0;4]};let mut data=MapLayoutData{schema_version:1,name:"scene".into(),entities:vec![base.clone(),MapEntityData{name:"SAME".into(),..base}]};assert_eq!(data.to_entities(),Err(MapLayoutError::InvalidValue));data.entities.pop();data.entities[0].color[2]=1.1;assert_eq!(data.to_entities(),Err(MapLayoutError::InvalidValue));data.entities[0].color[2]=0.5;data.name=" ".into();assert_eq!(data.to_entities(),Err(MapLayoutError::InvalidValue));}
 #[test] fn validation_reports_multiple_entity_errors_in_order(){let data=MapLayoutData{schema_version:1,name:"scene".into(),entities:vec![MapEntityData{id:1,name:"bad".into(),kind:"unknown".into(),tags:vec![],position:[f32::NAN,0.0,0.0],rotation:[0.0;3],scale:[0.0,1.0,1.0],color:[2.0,0.0,0.0,1.0]}]};let issues=data.validate();assert!(issues.iter().any(|i|i.entity_index==Some(0)&&i.field=="kind"));assert!(issues.iter().any(|i|i.field=="position"));assert!(issues.iter().any(|i|i.field=="scale"));assert!(issues.iter().any(|i|i.field=="color"));}
 #[test] fn oversized_json_is_rejected_before_parsing(){let input=format!("{{\"schema_version\":1,\"name\":\"{}\",\"entities\":[]}}","x".repeat(32*1024*1024));assert_eq!(MapLayoutData::from_json(&input),Err(MapLayoutError::InvalidJson));}
 #[test] fn layout_fingerprint_tracks_content_deterministically(){let a=MapLayoutData{schema_version:1,name:"scene".into(),entities:vec![]};let b=a.clone();assert_eq!(a.fingerprint(),b.fingerprint());assert!(a.has_same_content(&b));let mut changed=b;changed.name="other".into();assert_ne!(a.fingerprint(),changed.fingerprint());assert!(!a.has_same_content(&changed));}
 #[test] fn migration_upgrades_legacy_and_rejects_unknown_versions(){let old=MapLayoutData{schema_version:0,name:"legacy".into(),entities:vec![]};assert_eq!(old.migrate_to_current().unwrap().schema_version,1);let future=MapLayoutData{schema_version:99,name:"future".into(),entities:vec![]};assert_eq!(future.migrate_to_current(),Err(MapLayoutError::UnsupportedVersion(99)));}
 #[test] fn duplicate_id_repair_is_deterministic_and_preserves_first(){let entity=MapEntityData{id:5,name:"a".into(),kind:"standard".into(),tags:vec![],position:[0.0;3],rotation:[0.0;3],scale:[1.0;3],color:[1.0;4]};let mut data=MapLayoutData{schema_version:1,name:"map".into(),entities:vec![entity.clone(),MapEntityData{name:"b".into(),..entity.clone()},MapEntityData{id:6,name:"c".into(),..entity}]};assert_eq!(data.repair_duplicate_ids(),1);assert_eq!(data.entities.iter().map(|e|e.id).collect::<Vec<_>>(),vec![5,7,6]);}
 #[test] fn merge_resolves_id_and_name_collisions_and_reports_remaps(){let entity=MapEntityData{id:2,name:"crate".into(),kind:"crate".into(),tags:vec![],position:[0.0;3],rotation:[0.0;3],scale:[1.0;3],color:[1.0;4]};let mut target=MapLayoutData{schema_version:1,name:"target".into(),entities:vec![entity.clone()]};let report=target.merge_entities([entity]);assert_eq!(report.id_remap,vec![(2,3)]);assert_eq!(report.renamed_entities,vec![("crate".into(),"crate_2".into())]);assert_eq!(target.entities[1].id,3);}
}
