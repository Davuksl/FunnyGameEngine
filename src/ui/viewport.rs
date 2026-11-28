use cgmath::Vector3;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewportBounds { pub min:Vector3<f32>, pub max:Vector3<f32> }

impl ViewportBounds {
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
}

#[cfg(test)]mod tests{use super::*;use cgmath::InnerSpace;#[test]fn bounds_center_and_fit_distance_cover_entities(){let b=ViewportBounds::from_transforms([(Vector3::new(-2.0,0.0,1.0),Vector3::new(1.0,2.0,1.0)),(Vector3::new(4.0,2.0,-1.0),Vector3::new(2.0,1.0,1.0))]).unwrap();assert_eq!(b.center(),Vector3::new(1.0,1.0,0.0));assert!(b.fit_distance(1.0).unwrap()>b.radius());}
#[test]fn empty_or_invalid_inputs_are_safe(){assert!(ViewportBounds::from_transforms(std::iter::empty()).is_none());assert!(ViewportBounds::from_transforms([(Vector3::new(f32::NAN,0.0,0.0),Vector3::new(1.0,1.0,1.0))]).is_none());let b=ViewportBounds{min:Vector3::new(0.0,0.0,0.0),max:Vector3::new(0.0,0.0,0.0)};assert_eq!(b.radius(),0.5);assert!(b.fit_distance(0.0).is_none());}}
