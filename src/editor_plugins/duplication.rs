use crate::types::TransformData;
use cgmath::Vector3;

#[derive(Debug,Clone,PartialEq)]pub struct DuplicateItem{pub source_id:u64,pub name:String,pub transform:TransformData}
pub fn duplicate_line(source_id:u64,name:&str,transform:&TransformData,count:usize,offset:Vector3<f32>)->Vec<DuplicateItem>{(1..=count).map(|index|{let mut copy=transform.clone();copy.position+=offset*index as f32;DuplicateItem{source_id,name:format!("{}_copy{}",name,index),transform:copy}}).collect()}
pub fn duplicate_grid(source_id:u64,name:&str,transform:&TransformData,columns:usize,rows:usize,spacing:Vector3<f32>)->Vec<DuplicateItem>{let mut out=Vec::with_capacity(columns.saturating_mul(rows));for row in 0..rows{for column in 0..columns{if row==0&&column==0{continue}let mut copy=transform.clone();copy.position+=Vector3::new(spacing.x*column as f32,spacing.y*row as f32,spacing.z*column as f32);out.push(DuplicateItem{source_id,name:format!("{}_r{}_c{}",name,row+1,column+1),transform:copy});}}out}

#[cfg(test)]mod tests{use super::*;#[test]fn line_duplicates_have_incremental_offsets(){let source=TransformData::default();let copies=duplicate_line(7,"Crate",&source,3,Vector3::new(2.0,0.0,0.0));assert_eq!(copies.len(),3);assert_eq!(copies[2].transform.position.x,6.0);assert_eq!(copies[0].source_id,7);}
#[test]fn grid_duplicates_skip_original_cell_and_preserve_rotation(){let mut source=TransformData::default();source.rotation=Vector3::new(0.0,45.0,0.0);let copies=duplicate_grid(2,"Ramp",&source,3,2,Vector3::new(2.0,1.0,0.0));assert_eq!(copies.len(),5);assert_eq!(copies[0].name,"Ramp_r1_c2");assert_eq!(copies[3].transform.position,Vector3::new(0.0,1.0,0.0));assert_eq!(copies[0].transform.rotation,source.rotation);}}
