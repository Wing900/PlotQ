// Frozen official hover queries; generated from tests/fixtures/pane-facade.json.
use super::*;
use crate::solve::{camera3d::{standard::*,Projection3d},scale::{Scale,builtin::BuiltinTransform}};
fn close(a:f64,b:f64) {assert!((a-b).abs()<=3e-11+3e-11*b.abs(),"{a} != {b}");}
#[test] fn standard_pane_queries_match_official_oracle(){
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([32.69935362819165, 14.09574672567276, -96.9085121254693]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 0");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([13.166298373881421, -5.901127293272949, 7.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 0");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.4480934467375237, 1.3885386370826827, 7.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 0");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-9.667363720753208, 10.306382232222667, 7.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([32.69935362819165, -10.09574672567276, -96.9085121254693]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 1");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([13.166298373881416, 9.90112729327295, 7.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 1");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.44809344673751905, 2.6114613629173173, 7.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 1");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-9.667363720753212, -6.306382232222666, 7.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([2.0, 47.286335742025265, 2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 2");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([11.374999999999996, 3.53633574202526, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 2");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.9999999999999993, -3.0, 2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 2");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-5.183762248860752, -3.0, 8.465386023974675]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([2.0, -43.286335742025265, 2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 3");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([11.374999999999996, 0.4636642579747372, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 3");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.9999999999999993, 7.0, 2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 3");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-5.183762248860752, 7.0, 8.465386023974675]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([77.47722623670879, 2.0000000000000027, 2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 4");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([4.56055957004213, -4.249999999999999, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,0,"case 4");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0000000000000004, 2.0000000000000004, 2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,0,"case 4");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0000000000000004, 6.598698642097647, 8.20824316683182]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([77.47722623670879, 1.9999999999999973, 2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 5");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([4.56055957004213, 8.25, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,0,"case 5");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0000000000000004, 1.9999999999999998, 2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,0,"case 5");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0000000000000004, -2.598698642097647, 8.20824316683182]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([43856219470.845215, 17279638181.532516, -141297874462.95615]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 6");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([12.666568856450107, -5.614698409756758, 7.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 6");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.44809344673750684, 1.3885386370826835, 7.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 6");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-9.159395639809144, 9.85855473197471, 7.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([43856219470.845215, -17279638177.532516, -141297874462.95615]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 7");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([12.666568856450107, 9.614698409756755, 7.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 7");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.44809344673750684, 2.6114613629173156, 7.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 7");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-9.159395639809144, -5.858554731974712, 7.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([2.0, 64694765347.75038, 2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 8");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([11.704214802612555, -3.0, -3.1755812280600315]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 8");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.9999999999999991, -3.0, 1.9999999999999998]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 8");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-4.469476535075039, -3.0, 7.822528881567534]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([2.0, -64694765343.75038, 2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 9");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([11.704214802612555, 7.0, -3.1755812280600315]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 9");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.9999999999999991, 7.0, 1.9999999999999998]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 9");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-4.469476535075039, 7.0, 7.822528881567534]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([107824608911.58398, 2.0000039504089933, 2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 10");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0, -4.469476534875039, -3.1755812279000315]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 10");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0, 1.9999999999999998, 1.9999999999999998]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 10");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0, 6.312984356583359, 7.822528881387534]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([107824608911.58398, 1.9999960495910067, 2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 11");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0, 8.469476534875039, -3.1755812279000315]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 11");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0, 1.9999999999999998, 1.9999999999999998]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 11");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0, -2.31298435658336, 7.822528881387534]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [0.2, 30.0], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([23.484487379722008, 10.03627725096534, -70.20668885981253]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 12");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([659.1193384183058, 0.046743176399569784, 30.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 12");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.1255546762696786, 1.8030843856054344, 29.999999999999982]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 12");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.007081916539688551, 157.26069917220912, 30.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [30.0, 0.2], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([23.484487379722008, -7.451314750244182, -70.20668885981253]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 13");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([659.1193384183058, 128.36098147697166, 30.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 13");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.1255546762696786, 3.3276312788795703, 29.999999999999982]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 13");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.007081916539688551, 0.03815320694606392, 30.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [0.2, 30.0], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([1.2924812503605783, 34.02915227396298, 1.2924812503605783]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 14");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([268.63412477313716, 5.289276895852129, 0.2]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 14");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([2.449489742783178, 0.2000000000000001, 2.4494897427831788]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 14");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.0669612267560118, 0.2000000000000001, 62.517647368473654]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [30.0, 0.2], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([1.2924812503605783, -31.44418977324182, 1.2924812503605783]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 15");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([268.63412477313716, 1.134370561069549, 0.2]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 15");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([2.449489742783178, 30.0, 2.4494897427831788]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 15");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.06696122675601174, 30.0, 62.517647368473654]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [0.2, 30.0], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([55.85359962303124, 1.2924812503605803, 1.2924812503605783]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 16");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([8.83642824256714, 0.10691006369278437, 0.2]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,0,"case 16");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.19999999999999998, 2.449489742783178, 2.4494897427831788]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,0,"case 16");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.19999999999999998, 24.535471993483043, 54.95990762912863]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [30.0, 0.2], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([55.85359962303124, 1.2924812503605763, 1.2924812503605783]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 17");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([8.83642824256714, 56.12193831669145, 0.2]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,0,"case 17");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.19999999999999998, 2.449489742783177, 2.4494897427831788]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,0,"case 17");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.19999999999999998, 0.24454389960762454, 54.95990762912863]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [0.2, 30.0], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([31702865900.38024, 12491137145.013567, -102141671584.66911]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 18");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([513.1193003987485, 0.05395699568116888, 30.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 18");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.1255546762696778, 1.8030843856054335, 30.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 18");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.009134594948510441, 125.65183961571122, 30.000000000000025]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [30.0, 0.2], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([31702865900.38024, -12491137142.428606, -102141671584.66911]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 19");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([513.119300398746, 111.19966788836626, 30.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 19");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.125554676269672, 3.3276312788795757, 30.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 19");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.009134594948510384, 0.04775099209331258, 30.000000000000025]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [0.2, 30.0], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([1.2924812503605783, 46766672892.15305, 1.2924812503605783]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 20");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([316.81178322128676, 0.2, 0.1831563238195844]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 20");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([2.4494897427831783, 0.2, 2.4494897427831788]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 20");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.09577639611392212, 0.2, 45.30133970446736]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [30.0, 0.2], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([1.2924812503605783, -46766672889.56809, 1.2924812503605783]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 21");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([316.81178322128676, 30.0, 0.1831563238195844]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 21");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([2.4494897427831783, 30.0, 2.4494897427831788]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 21");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.09577639611392212, 30.0, 45.30133970446736]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [0.2, 30.0], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([77944454819.39343, 1.2924841060396148, 1.2924812503605783]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 22");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.2, 0.09577639612352008, 0.18315632383426808]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 22");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.2, 2.4494897427831788, 2.4494897427831788]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 22");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.2, 21.262796420244232, 45.30133970038155]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [30.0, 0.2], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([77944454819.39343, 1.2924783946815417, 1.2924812503605783]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 23");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.2, 62.645915307378814, 0.18315632383426808]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 23");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.2, 2.4494897427831783, 2.4494897427831788]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 23");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.2, 0.2821830149437644, 45.30133970038155]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([18.433818978158097, 7.486037126154009, -57.83733897577574]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 24");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([456.51839496428204, -21.416257986168503, 7.000000000000002]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 24");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-0.49075510416261653, 0.007331635546131687, 7.000000000000002]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 24");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-274.73503053877226, 65.76000532355195, 7.000000000000002]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([18.433818978158097, -6.75008355556482, -57.83733897577574]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 25");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([456.5183949642788, 49.97126863439323, 7.000000000000002]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 25");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-0.4907551041626185, 0.6550265779841378, 7.000000000000002]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 25");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-274.73503053877175, -28.18285942437936, 7.000000000000002]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([0.3679767852945943, 27.017912315440643, 0.3679767852945943]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 26");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([135.6406797314991, 1.144866569574674, -3.000000000000001]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 26");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.33117910676513457, -3.000000000000001, 0.33117910676513457]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 26");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-13.172476257556289, -3.000000000000001, 18.891677211905147]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([0.3679767852945943, -26.281958744851455, 0.3679767852945943]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 27");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([135.6406797314991, -0.4825083560444083, -3.000000000000001]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 27");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.33117910676513457, 7.000000000000002, 0.33117910676513457]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 27");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-13.172476257556298, 7.000000000000002, 18.891677211905165]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([44.78453600220468, 0.36797678529459593, 0.3679767852945943]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 28");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.687324878114372, -6.997113931370693, -3.000000000000001]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,0,"case 28");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.000000000000002, 0.33117910676513485, 0.3311791067651346]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,0,"case 28");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.000000000000002, 5.333592971876306, 15.871182197359257]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([44.78453600220468, 0.3679767852945927, 0.3679767852945943]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 29");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.6873248781143613, 16.32659917319827, -3.000000000000001]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,0,"case 29");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.000000000000001, 0.33117910676513473, 0.3311791067651346]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,0,"case 29");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.000000000000001, -2.2858255593755574, 15.871182197359222]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([25808345990.17298, 10168657630.167141, -83150451086.87537]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 30");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([325.40093141189135, -17.638647628686584, 7.000000000000002]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 30");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-0.49075510416261114, 0.007331635546134835, 7.000000000000002]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 30");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-194.73788488773116, 48.55052196454886, 7.000000000000002]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([25808345990.17298, -10168657629.431187, -83150451086.87537]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 31");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([325.40093141189135, 41.15684446693541, 7.000000000000002]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 31");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-0.49075510416261114, 0.6550265779841358, 7.000000000000002]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 31");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-194.73788488773116, -20.80736655623521, 7.000000000000002]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([0.3679767852945943, 38071336472.00519, 0.3679767852945943]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 32");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([169.53427476873742, -3.000000000000001, -3.3789670042220274]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 32");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.3311791067651346, -3.000000000000001, 0.33117910676513457]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 32");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-8.118902306429993, -3.000000000000001, 12.221300381767545]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([0.3679767852945943, -38071336471.26924, 0.3679767852945943]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 33");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([169.53427476873742, 7.000000000000002, -3.3789670042220274]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 33");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.3311791067651346, 7.000000000000002, 0.33117910676513457]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 33");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-8.118902306429993, 7.000000000000002, 12.221300381767545]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([63452227453.09667, 0.36797911001668243, 0.3679767852945943]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 34");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.000000000000001, -8.118902305329868, -3.378967003855743]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 34");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.000000000000001, 0.3311791067651349, 0.33117910676513457]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 34");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.000000000000001, 4.394928624222992, 12.221300380277135]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([63452227453.09667, 0.3679744605725062, 0.3679767852945943]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 35");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.000000000000001, 18.944105379103046, -3.378967003855743]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 35");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.000000000000001, 0.33117910676513473, 0.33117910676513457]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 35");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.000000000000001, -1.953101081639024, 12.221300380277135]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([23.754079651353738, 9.997479223198914, -72.08559438936338]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 36");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([33.34287847747275, -7.099388127194773, 6.999999999999999]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 36");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-0.09441337225960308, 0.6050512212553912, 6.999999999999999]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 36");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-18.6122418863837, 16.37314708861835, 6.999999999999999]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([23.754079651353738, -7.8911329644422326, -72.08559438936338]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 37");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([33.342878477472766, 14.789396827709549, 6.999999999999999]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 37");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-0.09441337225960109, 1.5692914124507087, 6.999999999999999]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 37");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-18.61224188638368, -7.905990179152212, 6.999999999999999]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([1.0531731293783408, 34.54055162123182, 1.0531731293783408]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 38");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([21.379768036829013, 2.388773166231957, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 38");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.074939264053328, -2.999999999999999, 1.0749392640533286]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 38");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-5.840751845518197, -2.999999999999999, 10.272611737473248]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([1.0531731293783408, -32.43420536247513, 1.0531731293783408]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 39");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([21.379768036829013, -0.08289436580022727, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 39");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.074939264053328, 6.999999999999999, 1.0749392640533286]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 39");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-5.840751845518199, 6.999999999999999, 10.272611737473252]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([56.86547061580082, 1.0531731293783428, 1.0531731293783408]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 40");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([3.4437593658519168, -4.471496902757689, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,0,"case 40");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-2.999999999999999, 1.0749392640533286, 1.0749392640533286]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,0,"case 40");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-2.999999999999999, 6.279727443063517, 9.614500900009373]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([56.86547061580082, 1.0531731293783388, 1.0531731293783408]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 41");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([3.4437593658519168, 9.71867455712379, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,0,"case 41");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-2.999999999999999, 1.074939264053329, 1.0749392640533286]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,0,"case 41");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-2.999999999999999, -2.5943416851022603, 9.614500900009373]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([32429866461.01803, 12777580135.082565, -104483953597.14929]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 42");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([29.46206105220154, -6.572500569568695, 6.999999999999999]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 42");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-0.09441337225960927, 0.6050512212553956, 6.999999999999999]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 42");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-16.391686970641693, 14.631854189408301, 6.999999999999999]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([32429866461.01803, -12777580132.97622, -104483953597.14929]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 43");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([29.46206105220154, 13.759977185171337, 6.999999999999999]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 43");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-0.09441337225960927, 1.5692914124507045, 6.999999999999999]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 43");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-16.391686970641693, -7.018901361823878, 6.999999999999999]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([1.0531731293783408, 47839112132.27244, 1.0531731293783408]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 44");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([23.204019896984043, -2.999999999999999, -3.1864818189528226]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 44");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.074939264053328, -2.999999999999999, 1.0749392640533286]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 44");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-4.769481387151108, -2.999999999999999, 8.698995796320773]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([1.0531731293783408, -47839112130.166084, 1.0531731293783408]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 45");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([23.204019896984043, 6.999999999999999, -3.1864818189528226]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 45");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.074939264053328, 6.999999999999999, 1.0749392640533286]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 45");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-4.769481387151108, 6.999999999999999, 8.698995796320773]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([79731853553.08528, 1.053176050542948, 1.0531731293783408]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 46");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0, -4.769481386873341, -3.186481818780223]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 46");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0, 1.0749392640533286, 1.0749392640533286]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 46");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0, 5.804779184100452, 8.698995795912513]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([79731853553.08528, 1.0531702082137337, 1.0531731293783408]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 47");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0, 10.28340700836901, -3.186481818780223]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 47");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0, 1.074939264053329, 1.0749392640533286]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 47");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0, -2.3212298484276728, 8.698995795912513]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.02, 0.97], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([9.733049308593861, 3.7801805543226052, -31.739479023978426]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 48");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.9996710834043373, 0.0024012843061892463, 0.9699999999999999]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 48");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.20565906574084453, 0.34110348493457937, 0.9699999999999999]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 48");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.00015006681166240804, 0.9973011158402749, 0.9699999999999999]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.97, 0.02], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([9.733049308593861, -3.9607261548045365, -31.739479023978426]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 49");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.9996710834043373, 0.9963654390484415, 0.9699999999999999]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 49");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.20565906574084433, 0.5603688073202752, 0.9699999999999999]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 49");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.0001500668116624079, 0.0017825326935774098, 0.9699999999999999]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.02, 0.97], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-0.09027280024096573, 14.400659761747258, -0.09027280024096573]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 50");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.9987700649785392, 0.7158765531187798, 0.020000000000000004]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 50");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.4482210952924772, 0.020000000000000004, 0.4482210952924772]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 50");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.00406690168582114, 0.020000000000000004, 0.9896029659570625]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.97, 0.02], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-0.09027280024096573, -14.58120536222919, -0.09027280024096573]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 51");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.9987700649785392, 0.20753957344225782, 0.020000000000000004]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 51");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.4482210952924772, 0.9699999999999999, 0.4482210952924772]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 51");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.0040669016858211355, 0.9699999999999999, 0.9896029659570625]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.02, 0.97], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([24.061281469739406, -0.09027280024096485, -0.09027280024096573]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 52");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.8427374477188103, 0.008059511465692514, 0.020000000000000004]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,0,"case 52");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.01999999999999999, 0.4482210952924772, 0.4482210952924772]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,0,"case 52");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.01999999999999999, 0.9600908808780401, 0.9874613621841801]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.97, 0.02], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([24.061281469739406, -0.09027280024096662, -0.09027280024096573]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 53");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.8427374477188103, 0.9878366325208883, 0.020000000000000004]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,0,"case 53");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.01999999999999999, 0.4482210952924774, 0.4482210952924772]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,0,"case 53");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.01999999999999999, 0.026696987879621627, 0.9874613621841801]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.02, 0.97], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([14033317298.245193, 5529219077.857686, -45213151748.286644]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 54");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.9995247435888414, 0.0029638175683454346, 0.9699999999999999]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 54");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.20565906574084716, 0.3411034849345803, 0.9699999999999999]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 54");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.00021817102120023687, 0.9962500607775827, 0.9699999999999999]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.97, 0.02], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([14033317298.245193, -5529219078.038232, -45213151748.286644]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 55");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.9995247435888414, 0.995515292888037, 0.9699999999999999]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 55");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.20565906574084716, 0.5603688073202763, 0.9699999999999999]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 55");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.00021817102120023687, 0.002477609856417706, 0.9699999999999999]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.02, 0.97], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-0.09027280024096573, 20701332231.32148, -0.09027280024096573]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 56");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.9990347194691268, 0.020000000000000004, 0.01761578482440017]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 56");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.4482210952924772, 0.020000000000000004, 0.4482210952924772]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 56");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.006864399116786213, 0.020000000000000004, 0.9834084547045533]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.97, 0.02], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-0.09027280024096573, -20701332231.50202, -0.09027280024096573]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 57");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.9990347194691268, 0.9700000000000001, 0.01761578482440017]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 57");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.4482210952924772, 0.9700000000000001, 0.4482210952924772]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 57");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.006864399116786213, 0.9700000000000001, 0.9834084547045533]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.02, 0.97], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([34502220385.59598, -0.09027153617070313, -0.09027280024096573]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 58");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.020000000000000004, 0.006864399117790795, 0.017615784826440252]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 58");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.020000000000000004, 0.4482210952924772, 0.4482210952924772]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 58");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.020000000000000004, 0.95119615161368, 0.9834084547023895]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.97, 0.02], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([34502220385.59598, -0.09027406431122834, -0.09027280024096573]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 59");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.020000000000000004, 0.9896339296072958, 0.017615784826440252]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 59");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.020000000000000004, 0.4482210952924773, 0.4482210952924772]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 59");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.020000000000000004, 0.03274750688105911, 0.9834084547023895]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [3.0, -7.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-32.69935362819165, -14.09574672567276, 96.9085121254693]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 60");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([15.04613043525519, -3.97665800679144, -3.0000000000000004]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 60");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([3.5519065532625023, 2.611461362917324, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 60");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([-5.5900541257715055, 10.671065010941934, -3.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [-7.0, 3.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-32.69935362819165, 10.09574672567276, 96.9085121254693]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 61");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([15.046130435255186, 7.976658006791441, -2.9999999999999996]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 61");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([3.5519065532624987, 1.388538637082676, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 61");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([-5.590054125771509, -6.671065010941935, -3.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [3.0, -7.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-2.0, -47.286335742025265, -2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,1,"case 62");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([10.63278623043398, 7.0, -2.6041526562314585]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 62");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([1.9999999999999993, 7.0, 2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 62");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([-3.7551908202893234, 7.0, 7.1796717382603905]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [-7.0, 3.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-2.0, 43.286335742025265, -2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,1,"case 63");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([10.632786230433982, -3.0000000000000004, -2.6041526562314585]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 63");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([1.9999999999999993, -3.0000000000000004, 2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 63");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([-3.755190820289324, -3.0000000000000004, 7.1796717382603905]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [3.0, -7.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-77.47722623670879, -2.0000000000000027, -2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,0,"case 64");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([7.0, -4.040905106003611, -2.832724084802889]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,0,"case 64");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([7.0, 2.0000000000000004, 2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,0,"case 64");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([7.0, 6.027270070669076, 7.436814595403249]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [-7.0, 3.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-77.47722623670879, -1.9999999999999973, -2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,0,"case 65");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([7.0, 8.040905106003612, -2.832724084802889]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,0,"case 65");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([7.0, 1.9999999999999993, 2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,0,"case 65");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([7.0, -2.0272700706690756, 7.436814595403249]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [3.0, -7.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-43856219470.845215, -17279638181.532516, 141297874462.95615]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 66");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([15.770381962110354, -4.39177568342648, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 66");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([3.5519065532624867, 2.611461362917325, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 66");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([-6.055582532604219, 11.081477457209909, -3.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [-7.0, 3.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-43856219470.845215, 17279638177.532516, 141297874462.95615]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 67");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([15.770381962110354, 8.391775683426477, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 67");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([3.5519065532624867, 1.3885386370826742, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 67");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([-6.055582532604219, -7.0814774572099095, -3.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [3.0, -7.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-2.0, -64694765347.75038, -2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 68");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([11.704214801112556, 7.0, -3.1755812272600314]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 68");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([1.9999999999999991, 7.0, 1.9999999999999998]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 68");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([-4.469476534075039, 7.0, 7.822528880667534]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [-7.0, 3.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-2.0, 64694765343.75038, -2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 69");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([11.704214801112556, -3.0, -3.1755812272600314]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 69");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([1.9999999999999991, -3.0, 1.9999999999999998]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 69");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([-4.469476534075039, -3.0, 7.822528880667534]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [3.0, -7.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-107824608911.58398, -2.0000039504089933, -2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 70");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([7.0, -4.469476534275039, -3.1755812274200315]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 70");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([7.0, 2.0, 1.9999999999999998]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 70");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([7.0, 6.312984356183359, 7.822528880847534]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [-7.0, 3.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,0).unwrap(),vertical_axis:0,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-107824608911.58398, -1.9999960495910067, -2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 71");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([7.0, 8.469476534275039, -3.1755812274200315]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 71");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([7.0, 1.9999999999999993, 1.9999999999999998]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 71");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([7.0, -2.31298435618336, 7.822528880847534]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-37.56340485018772, 48.04903044228747, 22.15957787612127]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 72");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([5.545031822927646, 8.816354489522306, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 72");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([6.295791297904933, -3.0000000000000004, -0.18892533485444085]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 72");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.44262322532807175, -3.0, 7.4888163572740405]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-37.56340485018772, -44.04903044228747, 22.15957787612127]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 73");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([5.545031822927646, -4.816354489522309, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 73");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([6.295791297904935, 7.0, -0.18892533485444174]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 73");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.44262322532807397, 7.0, 7.48881635727404]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([2.0, 2.0, 77.47722623670879]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 74");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-11.796095926292935, 8.89804796314647, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 74");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.9999999999999993, 2.0000000000000004, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 74");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([17.520607917079545, -2.598698642097645, -3.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([2.0, 2.0, 77.47722623670879]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 75");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-11.796095926292935, -4.8980479631464675, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 75");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.9999999999999993, 1.9999999999999993, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 75");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([17.520607917079545, 6.598698642097645, -3.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([2.0, 115.21583935506317, 2.000000000000005]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,1,"case 76");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-11.510381640578649, -3.0, -2.053114492173594]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 76");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.9999999999999993, -3.0, 1.9999999999999993]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 76");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([17.199179345650972, -3.0, 4.702076328115729]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([2.0, -111.21583935506317, 2.000000000000005]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,1,"case 77");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-11.510381640578649, 7.0, -2.053114492173594]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 77");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.9999999999999993, 7.0, 1.9999999999999993]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 77");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([17.199179345650972, 7.0, 4.702076328115729]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-56519149783.98246, 65784329205.267815, 28799396967.887527]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 78");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([5.727071984320152, 8.286647148012646, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 78");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([6.295791297904908, -3.0, -0.18892533485443774]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 78");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.28670137782253113, -3.0, 7.693342804227692]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-56519149783.98246, -65784329201.267815, 28799396967.887527]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 79");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([5.727071984320134, -4.286647148012661, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 79");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([6.295791297904895, 7.0, -0.1889253348544404]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 79");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.2867013778225178, 7.0, 7.69334280422769]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([2.0, 2.0, 107824608911.58398]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 80");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-10.938953069750076, 8.469476534875039, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 80");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.9999999999999991, 2.0, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 80");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([16.556322203468838, -2.3129843565833594, -3.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([2.0, 2.0, 107824608911.58398]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 81");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-10.938953069750076, -4.46947653487504, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 81");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.9999999999999991, 1.9999999999999998, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 81");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([16.556322203468838, 6.312984356583359, -3.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([2.0, 161736913366.37598, 2.0000071825618058]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 82");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-10.938953069550076, -3.0, -1.8816859208650234]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 82");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.9999999999999991, -3.0, 1.9999999999999998]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 82");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([16.556322203243838, -3.0, 4.587790613910015]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([2.0, -161736913362.37598, 2.0000071825618058]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 83");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-10.938953069550076, 7.0, -1.8816859208650234]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 83");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.9999999999999991, 7.0, 1.9999999999999998]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 83");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([16.556322203243838, 7.0, 4.587790613910015]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [0.2, 30.0], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-27.307186793708663, 34.58049044440273, 15.865474584701845]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 84");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([14.47127849597101, 74.53779952149519, 0.2]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 84");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([21.080408118574038, 0.2000000000000001, 0.8179852950256078]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 84");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.1224738355506296, 0.2, 38.325881719429546]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [30.0, 0.2], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-27.307186793708663, -31.99552794368157, 15.865474584701845]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 85");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([14.471278495970985, 0.08049607096691587, 0.2]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 85");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([21.08040811857394, 30.0, 0.8179852950256091]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 85");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.1224738355506247, 30.0, 38.32588171942952]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [0.2, 30.0], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([1.2924812503605783, 1.2924812503605783, 55.85359962303124]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 86");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.002437357587870656, 77.65220866688583, 0.19999999999999998]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 86");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([2.449489742783178, 2.4494897427831783, 0.19999999999999998]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 86");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([5841.1928852040855, 0.24454389960762468, 0.19999999999999998]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [30.0, 0.2], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([1.2924812503605783, 1.2924812503605783, 55.85359962303124]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 87");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.002437357587870656, 0.07726760259632709, 0.19999999999999998]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 87");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([2.449489742783178, 2.449489742783177, 0.19999999999999998]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 87");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([5841.1928852040855, 24.535471993483025, 0.19999999999999998]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [0.2, 30.0], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([1.2924812503605783, 83.13415880936657, 1.2924812503605818]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,1,"case 88");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.002812504886909406, 0.2000000000000001, 0.32142594051537]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 88");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([2.449489742783178, 0.2000000000000001, 2.4494897427831788]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 88");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([4972.282064813235, 0.2000000000000001, 9.48575914268963]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [30.0, 0.2], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([1.2924812503605783, -80.5491963086454, 1.2924812503605818]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,1,"case 89");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.002812504886909406, 30.0, 0.32142594051537]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 89");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([2.449489742783178, 30.0, 2.4494897427831788]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 89");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([4972.28206481324, 30.0, 9.485759142689634]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [0.2, 30.0], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-40856668633.092155, 47554298849.92412, 20818561907.494293]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 90");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([15.853330072092783, 57.162000045586915, 0.2]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 90");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([21.08040811857387, 0.2, 0.8179852950256098]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 90");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.0381167766994925, 0.2, 42.461856305334]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [30.0, 0.2], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-40856668633.092155, -47554298847.33916, 20818561907.494293]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 91");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([15.853330072092932, 0.10496483669596847, 0.2]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 91");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([21.080408118574145, 30.0, 0.8179852950256082]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 91");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.0381167766995034, 30.0, 42.46185630533398]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [0.2, 30.0], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([1.2924812503605783, 1.2924812503605783, 77944454819.39343]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 92");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.003744909763935851, 62.645915307378814, 0.2]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 92");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([2.4494897427831783, 2.4494897427831783, 0.2]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 92");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([3602.9992879021697, 0.2821830149437645, 0.2]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [30.0, 0.2], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([1.2924812503605783, 1.2924812503605783, 77944454819.39343]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 93");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.003744909763935851, 0.09577639612352003, 0.2]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 93");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([2.4494897427831783, 2.4494897427831774, 0.2]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 93");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([3602.9992879021697, 21.262796420244232, 0.2]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [0.2, 30.0], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([1.2924812503605783, 116916682228.44391, 1.292486442504281]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 94");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.0037449097643111376, 0.2, 0.35025580747711754]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 94");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([2.4494897427831783, 0.2, 2.4494897427831788]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 94");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([3602.99928749597, 0.2, 8.957823038319159]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [30.0, 0.2], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([1.2924812503605783, -116916682225.85895, 1.292486442504281]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 95");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.0037449097643111376, 29.999999999999982, 0.35025580747711765]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 95");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([2.4494897427831783, 29.999999999999982, 2.4494897427831797]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 95");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([3602.99928749597, 29.999999999999982, 8.957823038319162]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-22.914149519133538, 27.466740074589847, 12.231410686726951]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 96");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([2.6121065701916018, 23.96286987447217, -3.000000000000001]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 96");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([4.344031566885943, -3.000000000000001, -0.8281385171607992]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 96");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-0.49365229027754726, -3.000000000000001, 9.748245589563712]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-22.914149519133538, -26.73078650400066, 12.231410686726951]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 97");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([2.6121065701916018, -10.269801374773815, -3.000000000000001]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 97");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([4.344031566885949, 7.000000000000002, -0.8281385171607998]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 97");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-0.4936522902775461, 7.000000000000002, 9.748245589563707]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([0.3679767852945943, 0.3679767852945943, 44.78453600220468]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 98");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-1162.1662786917423, 25.32655771169272, -3.000000000000001]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 98");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.3311791067651346, 0.33117910676513496, -3.000000000000001]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 98");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([8722.927791051634, -2.2858255593755588, -3.000000000000001]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([0.3679767852945943, 0.3679767852945943, 44.78453600220468]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 99");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-1162.1662786917423, -10.854239019296882, -3.000000000000001]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 99");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.3311791067651346, 0.3311791067651346, -3.000000000000001]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 99");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([8722.927791051634, 5.3335929718763, -3.000000000000001]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([0.3679767852945943, 66.9928156106597, 0.36797678529459726]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,1,"case 100");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-957.6354758544963, -3.000000000000001, -1.8154665497798017]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 100");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.3311791067651346, -3.000000000000001, 0.3311791067651345]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 100");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([7015.937771094593, -3.000000000000001, 1.7622762111284256]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([0.3679767852945943, -66.25686204007053, 0.36797678529459726]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,1,"case 101");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-957.6354758544971, 7.000000000000002, -1.8154665497798022]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 101");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.3311791067651346, 7.000000000000002, 0.3311791067651344]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 101");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([7015.937771094593, 7.000000000000002, 1.7622762111284256]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-33260180434.529358, 38712518985.07548, 16947762716.699917]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 102");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([2.9549766422853767, 16.737042535454048, -3.000000000000001]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 102");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([4.3440315668857865, -3.000000000000001, -0.828138517160796]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 102");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-0.5762329717151367, -3.000000000000001, 11.197110028367822]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-33260180434.529358, -38712518984.33953, 16947762716.699917]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 103");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([2.9549766422853767, -7.173018229480301, -3.000000000000001]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 103");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([4.344031566885782, 7.000000000000002, -0.8281385171607956]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 103");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-0.5762329717151372, 7.000000000000002, 11.19711002836783]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([0.3679767852945943, 0.3679767852945943, 63452227453.09667]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 104");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-650.2257125333158, 18.944105379103046, -3.000000000000001]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 104");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.3311791067651346, 0.331179106765135, -3.000000000000001]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 104");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([4538.71204825436, -1.9531010816390237, -3.000000000000001]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([0.3679767852945943, 0.3679767852945943, 63452227453.09667]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 105");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-650.2257125333158, -8.118902305329877, -3.000000000000001]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 105");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.3311791067651346, 0.3311791067651347, -3.000000000000001]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 105");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([4538.71204825436, 4.39492862422299, -3.000000000000001]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([0.3679767852945943, 95178341179.46101, 0.3679810120620272]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 106");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-650.2257124452093, -3.000000000000002, -1.7246730627668303]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 106");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.3311791067651346, -3.000000000000002, 0.33117910676513446]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 106");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([4538.712047562475, -3.000000000000002, 1.7017472197864445]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([0.3679767852945943, -95178341178.72505, 0.3679810120620272]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 107");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-650.2257124452093, 7.000000000000002, -1.7246730627668303]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 107");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.3311791067651346, 7.000000000000002, 0.33117910676513446]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 107");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([4538.712047562475, 7.000000000000002, 1.7017472197864445]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-28.202333878118342, 35.10453291234144, 15.960349952412633]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 108");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([4.664832412369089, 11.238022948903428, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 108");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([5.777140349173742, -3.000000000000001, -0.5688008477194111]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 108");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-0.09846046520106028, -3.0, 7.9706907020642]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-28.202333878118342, -32.99818665358475, 15.960349952412633]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 109");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([4.664832412369089, -5.2692686680316845, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 109");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([5.7771403491737345, 6.999999999999999, -0.5688008477194084]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 109");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-0.0984604652010646, 6.999999999999999, 7.970690702064206]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([1.0531731293783408, 1.0531731293783408, 56.86547061580082]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 110");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-31.585804592260335, 11.474533977331498, -2.999999999999999]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 110");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.074939264053328, 1.0749392640533288, -2.999999999999999]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 110");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([97.70021624544773, -2.5943416851022585, -2.999999999999999]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([1.0531731293783408, 1.0531731293783408, 56.86547061580082]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 111");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-31.585804592260335, -5.392440397897718, -2.999999999999999]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 111");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.074939264053328, 1.0749392640533288, -2.999999999999999]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 111");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([97.70021624544773, 6.279727443063517, -2.999999999999999]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([1.0531731293783408, 84.77161935901205, 1.0531731293783446]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,1,"case 112");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-29.4278865849647, -2.999999999999999, -2.0828584675345696]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 112");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.074939264053328, -2.999999999999999, 1.0749392640533286]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 112");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([90.25469177645269, -2.999999999999999, 3.6052003849397254]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([1.0531731293783408, -82.66527310025538, 1.0531731293783446]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,1,"case 113");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-29.4278865849647, 6.999999999999999, -2.0828584675345696]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 113");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.074939264053328, 6.999999999999999, 1.0749392640533286]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 113");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([90.25469177645277, 6.999999999999999, 3.6052003849397254]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-41793581438.2278, 48644799691.00046, 21295966891.102165]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 114");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([4.918474219293094, 9.81094864658396, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 114");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([5.777140349173648, -3.0, -0.5688008477194024]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 114");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-0.21392145079678881, -3.0, 8.410348685245442]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-41793581438.2278, -48644799688.894104, 21295966891.102165]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 115");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([4.918474219293128, -4.520319491497589, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 115");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([5.777140349173688, 6.999999999999999, -0.5688008477194034]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 115");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-0.21392145079676922, 6.999999999999999, 8.410348685245438]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([1.0531731293783408, 1.0531731293783408, 79731853553.08528]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 116");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-25.54010348287835, 10.283407008369013, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 116");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.074939264053328, 1.0749392640533288, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 116");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([77.02092660804996, -2.3212298484276737, -3.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([1.0531731293783408, 1.0531731293783408, 79731853553.08528]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 117");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-25.54010348287835, -4.769481386873341, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 117");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.074939264053328, 1.0749392640533288, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 117");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([77.02092660804996, 5.804779184100452, -3.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([1.0531731293783408, 119597780329.10133, 1.0531784405867175]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 118");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-25.540103481610636, -3.0, -1.9303508564874752]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 118");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.074939264053328, -3.0, 1.074939264053328]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 118");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([77.02092660377517, -3.0, 3.4744926933009492]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([1.0531731293783408, -119597780326.99498, 1.0531784405867175]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 119");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-25.540103481610636, 6.999999999999999, -1.9303508564874752]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 119");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.074939264053328, 6.999999999999999, 1.074939264053328]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 119");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([77.02092660377517, 6.999999999999999, 3.4744926933009492]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.02, 0.97], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-12.749955289735949, 14.644710363011272, 6.36048279069832]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 120");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.9171386494400541, 0.9919529807395228, 0.020000000000000004]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 120");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.9506047184358504, 0.020000000000000004, 0.13935670501375624]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 120");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.20500142447510505, 0.020000000000000004, 0.9788813648455402]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.97, 0.02], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-12.749955289735949, -14.825255963493204, 6.36048279069832]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 121");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.9171386494400553, 0.0053245115006544715, 0.020000000000000004]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 121");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.9506047184358511, 0.9699999999999999, 0.1393567050137561]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 121");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.2050014244751076, 0.9699999999999999, 0.9788813648455402]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.02, 0.97], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-0.09027280024096573, -0.09027280024096573, 24.061281469739406]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 122");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([3.127336467720429e-05, 0.9924194873024973, 0.01999999999999999]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 122");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.4482210952924772, 0.4482210952924772, 0.01999999999999999]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 122");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.999986698193108, 0.0266969878796216, 0.01999999999999999]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.97, 0.02], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-0.09027280024096573, -0.09027280024096573, 24.061281469739406]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 123");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([3.127336467720429e-05, 0.0050150378200778355, 0.01999999999999999]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 123");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.4482210952924772, 0.4482210952924773, 0.01999999999999999]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 123");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.999986698193108, 0.9600908808780401, 0.01999999999999999]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.02, 0.97], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-0.09027280024096573, 36.137058604729596, -0.09027280024096412]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,1,"case 124");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([3.8600738559035235e-05, 0.020000000000000004, 0.0393859815851094]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 124");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.4482210952924772, 0.020000000000000004, 0.4482210952924772]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 124");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.9999831437367243, 0.020000000000000004, 0.8560677902777684]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.97, 0.02], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-0.09027280024096573, -36.31760420521153, -0.09027280024096412]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,1,"case 125");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([3.8600738559035235e-05, 0.9699999999999999, 0.0393859815851094]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 125");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.4482210952924772, 0.9699999999999999, 0.4482210952924772]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 125");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.9999831437367243, 0.9699999999999999, 0.8560677902777684]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.02, 0.97], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-18085260699.36882, 21049975947.41293, 9215365129.822992]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 126");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.926777830871629, 0.9881568276036751, 0.020000000000000004]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 126");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.9506047184358516, 0.02000000000000001, 0.1393567050137563]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 126");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.1869114039118356, 0.020000000000000004, 0.9817818010986081]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.97, 0.02], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-18085260699.36882, -21049975947.59347, 9215365129.822992]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 127");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.9267778308716277, 0.007846490403887596, 0.020000000000000004]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 127");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.9506047184358508, 0.9699999999999999, 0.13935670501375602]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 127");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.18691140391183322, 0.9699999999999999, 0.9817818010986081]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.02, 0.97], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-0.09027280024096573, -0.09027280024096573, 34502220385.59598]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 128");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([5.880783789670174e-05, 0.9896339296072958, 0.020000000000000004]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 128");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.4482210952924772, 0.4482210952924772, 0.020000000000000004]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 128");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.9999729316806151, 0.032747506881059076, 0.020000000000000004]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.97, 0.02], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-0.09027280024096573, -0.09027280024096573, 34502220385.59598]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 129");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([5.880783789670174e-05, 0.006864399117790802, 0.020000000000000004]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 129");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.4482210952924772, 0.4482210952924773, 0.020000000000000004]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 129");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.9999729316806151, 0.9511961516136802, 0.020000000000000004]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.02, 0.97], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-0.09027280024096573, 51753330578.43911, -0.09027050193139737]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 130");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([5.880783790536705e-05, 0.020000000000000004, 0.04445282821659399]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 130");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.4482210952924772, 0.020000000000000004, 0.4482210952924772]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 130");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.9999729316806106, 0.020000000000000004, 0.8453782509843857]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.97, 0.02], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-0.09027280024096573, -51753330578.61965, -0.09027050193139737]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 131");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([5.880783790536705e-05, 0.9699999999999999, 0.04445282821659399]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 131");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.4482210952924772, 0.9699999999999999, 0.4482210952924772]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 131");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.9999729316806106, 0.9699999999999999, 0.8453782509843857]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [3.0, -7.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([37.56340485018772, -48.04903044228747, -22.15957787612127]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,1,"case 132");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([7.540822336472324, 7.0, -4.164812522214867]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 132");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([-2.2957912979049633, 7.0, 4.188925334854437]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 132");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([1.7089493239741307, -4.7009070095722825, 7.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [-7.0, 3.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([37.56340485018772, 44.04903044228747, -22.15957787612127]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,1,"case 133");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([7.540822336472327, -3.0, -4.164812522214869]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 133");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([-2.2957912979049615, -3.0, 4.188925334854437]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 133");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([1.7089493239741307, 8.70090700957228, 7.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [3.0, -7.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-2.0, -2.0, -77.47722623670879]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 134");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([-10.08181021200722, 8.040905106003612, 7.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 134");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([1.9999999999999993, 2.0000000000000004, 7.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 134");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([15.592036488508116, -2.027270070669074, 7.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [-7.0, 3.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-2.0, -2.0, -77.47722623670879]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 135");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([-10.08181021200722, -4.04090510600361, 7.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 135");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([1.9999999999999993, 1.9999999999999993, 7.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 135");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([15.592036488508116, 6.027270070669074, 7.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [3.0, -7.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-2.0, -115.21583935506317, -2.000000000000005]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,1,"case 136");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([-10.367524497721504, 7.0, -1.710257349316451]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 136");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([1.9999999999999993, 7.0, 1.9999999999999998]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 136");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([15.913465059936685, 7.0, 4.473504899544301]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [-7.0, 3.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-2.0, 111.21583935506317, -2.000000000000005]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,1,"case 137");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([-10.367524497721504, -3.0000000000000004, -1.7102573493164512]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 137");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([1.9999999999999993, -3.0000000000000004, 1.9999999999999998]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 137");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([15.913465059936687, -3.0000000000000004, 4.473504899544301]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [3.0, -7.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([56519149783.98246, -65784329205.267815, -28799396967.887527]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 138");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([6.832505508880079, 7.0, -3.5632749080122403]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 138");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([-2.29579129790499, 7.0, 4.1889253348544395]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 138");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([1.6473946540794493, -4.583751609470872, 7.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [-7.0, 3.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([56519149783.98246, 65784329201.267815, -28799396967.887527]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 139");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([6.8325055088800735, -3.0, -3.5632749080122466]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 139");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([-2.2957912979050032, -3.0, 4.188925334854437]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 139");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([1.6473946540794315, 8.583751609470868, 7.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [3.0, -7.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-2.0, -2.0, -107824608911.58398]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 140");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([-10.938953068550076, 8.469476534275039, 7.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 140");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([1.9999999999999991, 2.0, 7.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 140");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([16.556322202118835, -2.3129843561833594, 7.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [-7.0, 3.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-2.0, -2.0, -107824608911.58398]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 141");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([-10.938953068550076, -4.4694765342750395, 7.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 141");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([1.9999999999999991, 1.9999999999999998, 7.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 141");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([16.556322202118835, 6.312984356183359, 7.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [3.0, -7.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-2.0, -161736913366.37598, -2.0000071825618058]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 142");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([-10.938953068750076, 7.0, -1.881685920625023]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 142");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([1.9999999999999991, 7.0, 2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 142");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([16.556322202343836, 7.0, 4.587790613750015]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [-7.0, 3.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,1).unwrap(),vertical_axis:1,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-2.0, 161736913362.37598, -2.0000071825618058]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 143");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([-10.938953068750076, -3.0, -1.881685920625023]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 143");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([1.9999999999999991, -3.0, 2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 143");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([16.556322202343836, -3.0, 4.587790613750015]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([32.23936681418189, -63.9390080836462, 20.419612176914985]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,1,"case 144");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-10.77814365197315, 7.0, 6.071396687190487]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 144");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-0.2929801109399641, 7.0, 0.6032841020637532]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 144");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([13.813415975499527, 5.128684476452646, -3.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([32.23936681418189, 67.9390080836462, 20.419612176914985]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,1,"case 145");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-10.778143651973151, -3.0, 6.071396687190484]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 145");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-0.29298011093996235, -3.0000000000000004, 0.60328410206375]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 145");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([13.81341597549954, -1.1286844764526358, -3.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([115.21583935506317, 2.0, 2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,0,"case 146");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0000000000000004, -7.006921093719101, 6.053114492173594]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,0,"case 146");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0000000000000004, 2.0000000000000004, 2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,0,"case 146");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0000000000000004, 12.13278623043399, -0.7020763281157301]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([115.21583935506317, 2.0, 2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,0,"case 147");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0000000000000004, 11.006921093719102, 6.053114492173594]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,0,"case 147");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0000000000000004, 1.9999999999999993, 2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,0,"case 147");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0000000000000004, -8.13278623043399, -0.7020763281157301]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([2.000000000000007, 2.0, 47.286335742025265]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 148");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-8.775643373291127, -7.578349665147671, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 148");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.999999999999998, 2.0000000000000004, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 148");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([9.18376224886075, 12.77564337329113, -3.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([2.000000000000007, 2.0, 47.286335742025265]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 149");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-8.775643373291127, 11.578349665147671, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 149");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.999999999999998, 1.9999999999999993, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 149");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([9.18376224886075, -8.775643373291132, -3.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([43199095450.831276, -94198582974.63742, 26313731683.307125]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 150");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-10.265056976062864, 7.0, 5.803817102110474]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 150");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-0.2929801109399537, 7.0, 0.6032841020637589]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 150");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([12.8011342302818, 5.8754599200449364, -3.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([43199095450.831276, 94198582978.63742, 26313731683.307125]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 151");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-10.265056976062867, -3.0, 5.803817102110474]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 151");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-0.2929801109399559, -3.0, 0.6032841020637585]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 151");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([12.801134230281798, -1.8754599200449356, -3.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([161736913366.37598, 2.0, 2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 152");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0, -6.6259687130333855, 5.881685920865023]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 152");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0, 2.0, 1.9999999999999998]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 152");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0, 11.704214802162557, -0.5877906139100156]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([161736913366.37598, 2.0, 2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 153");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0, 10.625968713033386, 5.881685920865023]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 153");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0, 1.9999999999999998, 1.9999999999999998]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 153");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0, -7.704214802162559, -0.5877906139100156]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([2.0000098760224834, 2.0, 64694765347.75038]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 154");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-7.704214802612558, -6.625968713433386, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 154");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.9999999999999984, 2.0, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 154");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([8.469476535075037, 11.704214802612556, -3.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([2.0000098760224834, 2.0, 64694765347.75038]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 155");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-7.704214802612558, 10.625968713433386, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 155");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.9999999999999984, 1.9999999999999998, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 155");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([8.469476535075037, -7.704214802612559, -3.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [0.2, 30.0], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([23.151971251872475, -46.373632156421486, 14.607684927977436]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,1,"case 156");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.0040591486359080504, 30.0, 18.83860323865752]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 156");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.7764298570730753, 30.0, 1.2165711113329967]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 156");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([911.5547313509358, 11.746430659646476, 0.2]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [30.0, 0.2], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([23.151971251872475, 48.95859465714265, 14.607684927977436]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,1,"case 157");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.004059148635908057, 0.2, 18.83860323865753]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 157");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.7764298570730769, 0.2000000000000001, 1.216571111332998]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 157");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([911.5547313509358, 0.5107934634656548, 0.2]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [0.2, 30.0], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([83.13415880936657, 1.2924812503605783, 1.2924812503605783]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,0,"case 158");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.2000000000000001, 0.02685884907817582, 18.666819455765413]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,0,"case 158");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.2000000000000001, 2.4494897427831783, 2.4494897427831788]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,0,"case 158");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.2000000000000001, 392.70133691195116, 0.6325271293256494]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [30.0, 0.2], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([83.13415880936657, 1.2924812503605783, 1.2924812503605783]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,0,"case 159");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.2000000000000001, 223.39006345865, 18.666819455765413]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,0,"case 159");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.2000000000000001, 2.449489742783177, 2.4494897427831788]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,0,"case 159");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.2000000000000001, 0.015278786792990407, 0.6325271293256494]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [0.2, 30.0], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([1.2924812503605834, 1.2924812503605783, 34.02915227396298]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 160");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.0110712661106048, 0.020171552594909332, 0.2000000000000001]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 160");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([2.449489742783177, 2.4494897427831783, 0.2000000000000001]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 160");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([89.60409315471988, 541.943436284383, 0.2000000000000001]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [30.0, 0.2], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([1.2924812503605834, 1.2924812503605783, 34.02915227396298]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 161");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.0110712661106048, 297.44859607456345, 0.2000000000000001]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 161");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([2.449489742783177, 2.449489742783177, 0.2000000000000001]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 161");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([89.60409315471988, 0.0110712661106048, 0.2000000000000001]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [0.2, 30.0], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([31227842860.595192, -68094447722.6819, 19021719540.745136]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 162");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.005249129622977394, 30.0, 16.474829923482712]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 162");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.7764298570730763, 30.0, 1.2165711113330016]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 162");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([548.9098243606625, 17.07698004267145, 0.2]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [30.0, 0.2], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([31227842860.595192, 68094447725.26686, 19021719540.745136]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 163");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.0052491296229773875, 0.2, 16.474829923482652]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 163");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.7764298570730755, 0.2, 1.2165711113329973]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 163");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([548.9098243606651, 0.3513501793061455, 0.2]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [0.2, 30.0], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([116916682228.44391, 1.2924812503605783, 1.2924812503605783]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 164");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.2, 0.032507690290467565, 17.130336947780627]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 164");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.2, 2.4494897427831783, 2.4494897427831788]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 164");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.2, 316.81178314985243, 0.6698055961067343]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [30.0, 0.2], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([116916682228.44391, 1.2924812503605783, 1.2924812503605783]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 165");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.2, 184.57171045952228, 17.130336947780627]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 165");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.2, 2.4494897427831774, 2.4494897427831788]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 165");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.2, 0.018938689528356298, 0.6698055961067343]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [0.2, 30.0], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([1.2924883895581696, 1.2924812503605783, 46766672892.15305]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 166");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.018938689524086057, 0.0325076902839522, 0.2]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 166");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([2.449489742783177, 2.4494897427831783, 0.2]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 166");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([62.6459153136567, 316.81178322128676, 0.2]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.2, 30.0], [30.0, 0.2], [0.2, 30.0]],scales:[BuiltinTransform::Separable(Scale::log(2.).unwrap());3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([1.2924883895581696, 1.2924812503605783, 46766672892.15305]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 167");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.018938689524086057, 184.57171049651515, 0.2]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 167");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([2.449489742783177, 2.4494897427831774, 0.2]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 167");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([62.6459153136567, 0.018938689524086037, 0.2]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([18.163127637443125, -38.43556705541895, 11.207482101012696]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,1,"case 168");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-583.1064874227495, 7.000000000000002, 3.7313631375740233]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 168");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-0.8832489103061352, 6.999999999999997, -0.4085616830698469]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 168");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([707.7257043041506, 1.9882201193112428, -3.000000000000001]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([18.163127637443125, 39.17152062600814, 11.207482101012696]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,1,"case 169");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-583.1064874227552, -3.000000000000001, 3.7313631375740024]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 169");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-0.8832489103061418, -3.000000000000001, -0.40856168306985213]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 169");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([707.7257043041475, -1.3258619057809566, -3.000000000000001]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([66.9928156106597, 0.3679767852945943, 0.3679767852945943]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,0,"case 170");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.000000000000001, -45.30126346743701, 3.6854302609754876]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,0,"case 170");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.000000000000001, 0.33117910676513496, 0.3311791067651346]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,0,"case 170");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.000000000000001, 226.6520116314221, -1.0999179975981563]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([66.9928156106597, 0.3679767852945943, 0.3679767852945943]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,0,"case 171");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.000000000000001, 105.70294809068635, 3.6854302609754876]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,0,"case 171");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.000000000000001, 0.3311791067651346, 0.3311791067651346]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,0,"case 171");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.000000000000001, -97.13657641346664, -1.0999179975981563]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([0.3679767852945984, 0.3679767852945943, 27.017912315440643]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 172");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-150.15364898238755, -66.71851970612605, -3.000000000000001]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 172");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.3311791067651342, 0.33117910676513496, -3.000000000000001]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 172");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([30.735777934297964, 350.35851429223754, -3.000000000000001]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([0.3679767852945984, 0.3679767852945943, 27.017912315440643]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 173");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-150.15364898238755, 155.67654598096075, -3.000000000000001]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 173");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.3311791067651342, 0.33117910676513457, -3.000000000000001]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 173");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([30.735777934297964, -150.15364898238755, -3.000000000000001]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([25421644074.865883, -55433634057.79424, 15485007594.25098]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 174");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-411.88710686006976, 7.000000000000002, 3.112686585304273]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 174");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-0.8832489103061378, 7.000000000000002, -0.40856168306984736]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 174");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([356.46185163486797, 3.2674988575482673, -3.000000000000001]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([25421644074.865883, 55433634058.53019, 15485007594.25098]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 175");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-411.887106860073, -3.000000000000001, 3.1126865853042505]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 175");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-0.8832489103061438, -3.000000000000001, -0.40856168306985297]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 175");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([356.46185163486797, -1.721375594204324, -3.000000000000001]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([95178341179.46101, 0.3679767852945943, 0.3679767852945943]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 176");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.000000000000001, -34.99609526607725, 3.2813108259846575]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 176");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.000000000000001, 0.331179106765135, 0.33117910676513457]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 176");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.000000000000001, 169.53427471705047, -1.0393890062561757]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([95178341179.46101, 0.3679767852945943, 0.3679767852945943]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 177");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.000000000000001, 81.65755562084689, 3.2813108259846575]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 177");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.000000000000001, 0.3311791067651347, 0.33117910676513457]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 177");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.000000000000001, -72.65754630730738, -1.0393890062561757]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([0.36798259709981457, 0.3679767852945943, 38071336472.00519]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 178");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-72.65754632945898, -34.9960952755613, -3.000000000000001]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 178");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.33117910676513423, 0.331179106765135, -3.000000000000001]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 178");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([18.944105381669957, 169.53427476873773, -3.000000000000001]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::SymLog {base:10.,threshold:2.,linear_scale:1.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([0.36798259709981457, 0.3679767852945943, 38071336472.00519]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 179");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-72.65754632945898, 81.65755564297636, -3.000000000000001]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 179");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.33117910676513423, 0.3311791067651347, -3.000000000000001]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 179");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([18.944105381669957, -72.65754632945911, -3.000000000000001]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([23.413938363929773, -47.70600521644946, 14.67371704256358]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,1,"case 180");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-24.540601462909407, 6.999999999999999, 5.42574660991645]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 180");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-0.647311542385629, 6.999999999999999, 0.020359454432376068]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 180");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([39.13046494337961, 4.119242917136905, -3.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([23.413938363929773, 49.81235147520615, 14.67371704256358]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,1,"case 181");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-24.540601462909397, -3.0, 5.425746609916451]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 181");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-0.6473115423856268, -2.999999999999999, 0.0203594544323774]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 181");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([39.13046494337961, -1.2977644114779914, -3.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([84.77161935901205, 1.0531731293783408, 1.0531731293783408]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,0,"case 182");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-2.999999999999999, -9.491544890317572, 5.397862947047607]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,0,"case 182");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-2.999999999999999, 1.0749392640533288, 1.0749392640533286]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,0,"case 182");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-2.999999999999999, 25.80981232334292, -0.9606016302033258]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([84.77161935901205, 1.0531731293783408, 1.0531731293783408]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,0,"case 183");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-2.999999999999999, 19.506419415882696, 5.397862947047607]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,0,"case 183");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-2.999999999999999, 1.0749392640533288, 1.0749392640533286]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,0,"case 183");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-2.999999999999999, -12.657410540434118, -0.9606016302033258]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([1.053173129378346, 1.0531731293783408, 34.54055162123182]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 184");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-14.886482141031792, -10.992555724510346, -2.999999999999999]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 184");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.0749392640533273, 1.0749392640533288, -2.999999999999999]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 184");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([12.33894318069148, 30.268999795792936, -2.999999999999999]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([1.053173129378346, 1.0531731293783408, 34.54055162123182]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 185");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-14.886482141031792, 22.489197414850118, -2.999999999999999]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 185");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.0749392640533273, 1.0749392640533288, -2.999999999999999]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 185");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([12.33894318069148, -14.886482141031799, -2.999999999999999]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([31943950336.12665, -69655969064.41512, 19457919877.032085]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 186");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-21.602051810158066, 6.999999999999999, 5.0283431083033925]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 186");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-0.6473115423856324, 6.999999999999999, 0.020359454432368296]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 186");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([30.460714891939524, 5.13253063031204, -3.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([31943950336.12665, 69655969066.52147, 19457919877.032085]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 187");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-21.602051810157953, -3.0, 5.028343108303418]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 187");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-0.6473115423856164, -3.0, 0.020359454432381397]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 187");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([30.460714891939475, -1.9248785299741933, -3.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([119597780329.10133, 1.0531731293783408, 1.0531731293783408]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 188");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0, -8.597335148655795, 5.141659995325808]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 188");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0, 1.0749392640533288, 1.0749392640533286]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 188");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0, 23.20401989438885, -0.8722348616124003]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([119597780329.10133, 1.0531731293783408, 1.0531731293783408]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 189");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0, 17.7365744149759, 5.141659995325808]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 189");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0, 1.0749392640533288, 1.0749392640533286]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 189");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-3.0, -11.351408494151665, -0.8722348616124003]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [-3.0, 7.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([1.0531804322898586, 1.0531731293783408, 47839112132.27244]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 190");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-11.351408495453978, -8.597335149553569, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 190");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.0749392640533273, 1.0749392640533288, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 190");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([10.283407008897079, 23.204019896984043, -3.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[-3.0, 7.0], [7.0, -3.0], [-3.0, 7.0]],scales:[BuiltinTransform::Asinh {width:3.};3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([1.0531804322898586, 1.0531731293783408, 47839112132.27244]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 191");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([-11.351408495453978, 17.736574416749477, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 191");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([1.0749392640533273, 1.0749392640533288, -3.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 191");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([10.283407008897079, -11.351408495453978, -3.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.02, 0.97], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([9.585860586167959, -21.189743616065936, 5.8037204650599294]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,1,"case 192");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([6.620465797115285e-05, 0.9699999999999999, 0.9422371572251651]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 192");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.13041323526464246, 0.9699999999999999, 0.22496736992549163]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 192");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.9997957922321022, 0.8906432588763155, 0.020000000000000004]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.97, 0.02], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([9.585860586167959, 21.009198015584, 5.8037204650599294]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,1,"case 193");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([6.620465797115272e-05, 0.01999999999999999, 0.9422371572251649]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 193");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.13041323526464207, 0.020000000000000004, 0.22496736992549107]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 193");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.9997957922321022, 0.07494836274923865, 0.020000000000000004]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.02, 0.97], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([36.137058604729596, -0.09027280024096573, -0.09027280024096573]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,0,"case 194");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.020000000000000004, 0.0010646039040617338, 0.9414996433553136]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,0,"case 194");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.020000000000000004, 0.4482210952924772, 0.4482210952924772]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,0,"case 194");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.020000000000000004, 0.9992959057584277, 0.0998647056527159]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.97, 0.02], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([36.137058604729596, -0.09027280024096573, -0.09027280024096573]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,0,"case 195");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.020000000000000004, 0.9983875160715177, 0.9414996433553136]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,0,"case 195");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.020000000000000004, 0.4482210952924773, 0.4482210952924772]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,0,"case 195");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.020000000000000004, 0.00046471769853934276, 0.0998647056527159]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.02, 0.97], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-0.09027280024096353, -0.09027280024096573, 14.400659761747258]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 196");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.0002894415939356673, 0.000699034458468918, 0.020000000000000004]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 196");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.4482210952924771, 0.4482210952924772, 0.020000000000000004]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 196");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.993849650469361, 0.9995614271417816, 0.020000000000000004]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.97, 0.02], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-0.09027280024096353, -0.09027280024096573, 14.400659761747258]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 197");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.0002894415939356673, 0.9989410200801835, 0.020000000000000004]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 197");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.4482210952924771, 0.4482210952924773, 0.020000000000000004]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 197");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.993849650469361, 0.0002894415939356675, 0.020000000000000004]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.02, 0.97], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([13823047694.779621, -30142101165.554516, 8419990378.911006]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 198");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([9.661736757060916e-05, 0.9699999999999999, 0.930523632924898]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 198");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.13041323526464196, 0.9699999999999999, 0.2249673699254915]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 198");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.9995695837969724, 0.9338596196808832, 0.020000000000000004]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.97, 0.02], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([13823047694.779621, 30142101165.373974, 8419990378.911006]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 199");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([9.661736757060857e-05, 0.020000000000000004, 0.9305236329248979]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 199");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.13041323526464124, 0.020000000000000004, 0.22496736992549068]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 199");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.9995695837969724, 0.044648088215713415, 0.020000000000000004]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.02, 0.97], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([51753330578.43911, -0.09027280024096573, -0.09027280024096573]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 200");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.020000000000000004, 0.0014090849599854298, 0.9341423927550663]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 200");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.020000000000000004, 0.4482210952924772, 0.4482210952924772]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 200");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.020000000000000004, 0.9990347194688071, 0.10769316267342867]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.97, 0.02], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([51753330578.43911, -0.09027280024096573, -0.09027280024096573]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 201");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.020000000000000004, 0.9978661324836426, 0.9341423927550663]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 201");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.020000000000000004, 0.4482210952924773, 0.4482210952924772]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 201");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.020000000000000004, 0.0006371630175408872, 0.10769316267342867]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.02, 0.97], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-0.09026964006530921, -0.09027280024096573, 20701332231.32148]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 202");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.0006371630173297655, 0.0014090849595707333, 0.020000000000000004]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 202");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.4482210952924771, 0.4482210952924772, 0.020000000000000004]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 202");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.9896339296088074, 0.9990347194691268, 0.020000000000000004]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[0.02, 0.97], [0.97, 0.02], [0.02, 0.97]],scales:[BuiltinTransform::Logit;3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-0.09026964006530921, -0.09027280024096573, 20701332231.32148]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 203");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.0006371630173297655, 0.9978661324842701, 0.020000000000000004]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 203");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.4482210952924771, 0.4482210952924773, 0.020000000000000004]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 203");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
for(a,b)in point.into_iter().zip([0.9896339296088074, 0.000637163017329766, 0.020000000000000004]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [3.0, -7.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-32.23936681418189, 63.9390080836462, -20.419612176914985]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 204");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([-7.99408993070746, 2.408892627722893, 7.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 204");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([4.292980110939942, -3.0000000000000004, 3.396715897936235]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 204");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([15.981994872441073, -3.0, -0.24370931052343625]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [-7.0, 3.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-32.23936681418189, -67.9390080836462, -20.419612176914985]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 205");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([-7.994089930707455, 1.591107372277117, 7.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,1,"case 205");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([4.292980110939943, 7.0, 3.3967158979362324]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,1,"case 205");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([15.981994872441081, 7.0, -0.24370931052343958]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [3.0, -7.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-115.21583935506317, -2.0, -2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,0,"case 206");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([7.0, -6.245016331814339, 5.710257349316452]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,0,"case 206");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([7.0, 2.0000000000000004, 2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,0,"case 206");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([7.0, 11.275643373291132, -0.4735048995443014]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [-7.0, 3.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-115.21583935506317, -2.0, -2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,0,"case 207");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([7.0, 10.24501633181434, 5.710257349316452]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,0,"case 207");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([7.0, 1.9999999999999993, 2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,0,"case 207");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([7.0, -7.275643373291133, -0.4735048995443014]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [3.0, -7.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-2.000000000000007, -2.0, -47.286335742025265]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 208");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([-6.632786230433982, -5.673587760385766, 7.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 208");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([1.9999999999999998, 2.0000000000000004, 7.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 208");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([7.755190820289323, 10.632786230433988, 7.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [-7.0, 3.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Perspective {focal_length:0.7}};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,0.7).unwrap();
for(a,b)in eye.into_iter().zip([-2.000000000000007, -2.0, -47.286335742025265]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],0.7).unwrap();
assert_eq!(pane,2,"case 209");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([-6.632786230433982, 9.673587760385766, 7.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],0.7).unwrap();
assert_eq!(pane,2,"case 209");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([1.9999999999999998, 1.9999999999999993, 7.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],0.7).unwrap();
assert_eq!(pane,2,"case 209");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([7.755190820289323, -6.632786230433988, 7.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [3.0, -7.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-43199095450.831276, 94198582974.63742, -26313731683.307125]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 210");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([-8.301290687488953, 2.7178732629399094, 7.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 210");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([4.292980110939951, -3.0, 3.3967158979362404]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 210");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([16.8713848435182, -3.0, -0.520700805266362]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [-7.0, 3.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[24.0, -73.0, 17.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-43199095450.831276, -94198582978.63742, -26313731683.307125]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 211");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([-8.301290687488953, 1.2821267370600924, 7.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 211");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([4.292980110939949, 7.0, 3.3967158979362404]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,1,"case 211");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([16.8713848435182, 7.0, -0.5207008052663624]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [3.0, -7.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-161736913366.37598, -2.0, -2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 212");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([7.0, -6.625968712500052, 5.881685920625023]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 212");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([7.0, 2.0, 1.9999999999999998]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 212");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([7.0, 11.704214801562557, -0.5877906137500156]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [-7.0, 3.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[0.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-161736913366.37598, -2.0, -2.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 213");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([7.0, 10.625968712500052, 5.881685920625023]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 213");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([7.0, 1.9999999999999998, 1.9999999999999998]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,0,"case 213");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([7.0, -7.704214801562559, -0.5877906137500156]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [3.0, -7.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-2.0000098760224834, -2.0, -64694765347.75038]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 214");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([-7.704214801112556, -6.625968712100052, 7.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 214");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([1.9999999999999998, 2.0, 7.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,false,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 214");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([8.469476534075037, 11.704214801112558, 7.0]){close(a,b);}
}
{
let request=StandardCamera3dRequest {limits:[[3.0, -7.0], [-7.0, 3.0], [3.0, -7.0]],scales:[BuiltinTransform::Separable(Scale::Linear);3],stored_box_aspect:normalize_box_aspect(Some([2.,3.,5.]),1.,2).unwrap(),vertical_axis:2,angles:[90.0, 0.0, 0.0],distance:10.,projection:Projection3d::Orthographic};
let query=solve_standard_camera3d(request).unwrap();
let limits=request.limits.map(|range|range.map(|value|request.scales[0].forward(value).unwrap()));
let eye=camera_location(limits,query.basis[2],10.,request.stored_box_aspect,f64::INFINITY).unwrap();
for(a,b)in eye.into_iter().zip([-2.0000098760224834, -2.0, -64694765347.75038]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[-0.08,0.06],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 215");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([-7.704214801112556, 10.625968712100052, 7.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.0,0.0],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 215");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([1.9999999999999998, 1.9999999999999998, 7.0]){close(a,b);}
let(mut point,pane)=pane_intersection(query.matrix,query.inverse,limits,[false,true,false],eye,[0.09,-0.04],f64::INFINITY).unwrap();
assert_eq!(pane,2,"case 215");
for (coordinate,scale) in point.iter_mut().zip(request.scales){*coordinate=scale.inverse(*coordinate).unwrap();}
point=point.map(|value|-value);
for(a,b)in point.into_iter().zip([8.469476534075037, -7.704214801112559, 7.0]){close(a,b);}
}
}
