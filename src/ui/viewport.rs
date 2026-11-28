use cgmath::Vector3;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewportBounds { pub min:Vector3<f32>, pub max:Vector3<f32> }
#[derive(Debug,Clone,Copy,PartialEq)]
pub struct CameraFrame { pub target:Vector3<f32>,pub distance:f32 }

impl ViewportBounds {
    /// Compute axis-aligned world bounds for entities with Euler rotations in
    /// degrees by projecting each local half-extent onto the world axes.
    pub fn from_entity_transforms<'a>(transforms:impl IntoIterator<Item=(Vector3<f32>,Vector3<f32>,Vector3<f32>)>)->Option<Self>{
        let mut bounds:Option<Self>=None;
        for (position,scale,rotation) in transforms {
            if [position.x,position.y,position.z,scale.x,scale.y,scale.z,rotation.x,rotation.y,rotation.z].iter().any(|v|!v.is_finite()){continue}
            let (sx,cx)=rotation.x.to_radians().sin_cos();let(sy,cy)=rotation.y.to_radians().sin_cos();let(sz,cz)=rotation.z.to_radians().sin_cos();
            let (m00,m01,m02)=(cz*cy,cz*sy*sx-sz*cx,cz*sy*cx+sz*sx);
            let (m10,m11,m12)=(sz*cy,sz*sy*sx+cz*cx,sz*sy*cx-cz*sx);
            let (m20,m21,m22)=(-sy,cy*sx,cy*cx);
            let (x,y,z)=(scale.x.abs(),scale.y.abs(),scale.z.abs());
            let extent=Vector3::new(m00.abs()*x+m01.abs()*y+m02.abs()*z,m10.abs()*x+m11.abs()*y+m12.abs()*z,m20.abs()*x+m21.abs()*y+m22.abs()*z);
            let min=position-extent;let max=position+extent;
            bounds=Some(match bounds{None=>Self{min,max},Some(mut b)=>{b.min.x=b.min.x.min(min.x);b.min.y=b.min.y.min(min.y);b.min.z=b.min.z.min(min.z);b.max.x=b.max.x.max(max.x);b.max.y=b.max.y.max(max.y);b.max.z=b.max.z.max(max.z);b}});
        }
        bounds
    }
    pub fn from_transforms<'a>(transforms:impl IntoIterator<Item=(Vector3<f32>,Vector3<f32>)>)->Option<Self>{
        let mut bounds:Option<Self>=None;
        for (position,scale) in transforms {
            if !position.x.is_finite()||!position.y.is_finite()||!position.z.is_finite()||!scale.x.is_finite()||!scale.y.is_finite()||!scale.z.is_finite(){continue}
            let extent=Vector3::new(scale.x.abs(),scale.y.abs(),scale.z.abs());let min=position-extent;let max=position+extent;
            bounds=Some(match bounds{None=>Self{min,max},Some(mut b)=>{b.min.x=b.min.x.min(min.x);b.min.y=b.min.y.min(min.y);b.min.z=b.min.z.min(min.z);b.max.x=b.max.x.max(max.x);b.max.y=b.max.y.max(max.y);b.max.z=b.max.z.max(max.z);b}});
        }
        bounds
    }
    pub fn center(self)->Vector3<f32>{(self.min+self.max)*0.5}
    pub fn radius(self)->f32{((self.max-self.min)*0.5).magnitude().max(0.5)}
    /// Return a camera distance that fits the bounding sphere in a perspective
    /// view. `vertical_fov_radians` must be finite and between zero and pi.
    pub fn fit_distance(self,vertical_fov_radians:f32)->Option<f32>{if !vertical_fov_radians.is_finite()||vertical_fov_radians<=0.0||vertical_fov_radians>=std::f32::consts::PI{return None}Some(self.radius()/(vertical_fov_radians*0.5).tan()*1.15)}
    pub fn camera_frame(self,vertical_fov_radians:f32,min_distance:f32,max_distance:f32)->Option<CameraFrame>{if !min_distance.is_finite()||!max_distance.is_finite()||min_distance<=0.0||max_distance<min_distance{return None}let distance=self.fit_distance(vertical_fov_radians)?.clamp(min_distance,max_distance);Some(CameraFrame{target:self.center(),distance})}
}

#[cfg(test)]mod tests{use super::*;use cgmath::InnerSpace;#[test]fn bounds_center_and_fit_distance_cover_entities(){let b=ViewportBounds::from_transforms([(Vector3::new(-2.0,0.0,1.0),Vector3::new(1.0,2.0,1.0)),(Vector3::new(4.0,2.0,-1.0),Vector3::new(2.0,1.0,1.0))]).unwrap();assert_eq!(b.center(),Vector3::new(1.0,1.0,0.0));assert!(b.fit_distance(1.0).unwrap()>b.radius());}
#[test]fn empty_or_invalid_inputs_are_safe(){assert!(ViewportBounds::from_transforms(std::iter::empty()).is_none());assert!(ViewportBounds::from_transforms([(Vector3::new(f32::NAN,0.0,0.0),Vector3::new(1.0,1.0,1.0))]).is_none());let b=ViewportBounds{min:Vector3::new(0.0,0.0,0.0),max:Vector3::new(0.0,0.0,0.0)};assert_eq!(b.radius(),0.5);assert!(b.fit_distance(0.0).is_none());}
#[test]fn rotated_long_prop_expands_world_bounds(){let bounds=ViewportBounds::from_entity_transforms([(Vector3::new(0.0,0.0,0.0),Vector3::new(4.0,0.25,0.25),Vector3::new(0.0,0.0,90.0))]).unwrap();assert!(bounds.max.y>3.9);assert!(bounds.max.x<0.3);}
#[test]fn camera_frame_targets_center_and_clamps_distance(){let b=ViewportBounds{min:Vector3::new(-1.0,-1.0,-1.0),max:Vector3::new(1.0,1.0,1.0)};let frame=b.camera_frame(1.0,2.0,3.0).unwrap();assert_eq!(frame.target,Vector3::new(0.0,0.0,0.0));assert!(frame.distance>=2.0&&frame.distance<=3.0);assert!(b.camera_frame(1.0,4.0,3.0).is_none());}}
