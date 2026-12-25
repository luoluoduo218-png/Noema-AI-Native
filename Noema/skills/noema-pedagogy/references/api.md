# Local API cards

## flow
Review draft(project,shots?) → finish(job_id,wait_seconds?). Batch edit by ID only for revisions. Inspect unresolved details. Local noema film FILE or trusted noema native DIR uses draft -o sheet.png then finish. Return the video on next=deliver. Check only flagged evidence on next=review.
## draw
use noema_cli::native::*;
pub fn draw(f:&Frame<'_>, rgba:&mut [u8])->Result<Measurements,String>
pub fn measure(f:&Frame<'_>)->Result<Measurements,String>
Keep generated film!(intro => measure). Omit => measure for pixel-dependent checks. f.time is chapter seconds, f.q=time/seconds. f.param("distance")? reads f64. f.params holds JSON. Call scene.render(f,rgba)? once. Return Ok(f.measurements(|| Measurements::from([("x".into(),x)]))). Only defer pure evidence work inside the closure. Reuse displayed values.
## layers
Canvas methods, in order. Logical 1600×900, top-left origin, y down. Use background(color), image(rect,&image,Sampling::Bilinear) or pixels([x,y],&image) for exact device pixels. points(&cloud) uses logical radius. One contiguous shared depth pass, then foreground. For a fixed projected grid keep Surface::new([nx,ny],point,color)? in f.resources and call scene.fixed_surface(grid)? first in the depth pass. For moving geometry use scene.surface([nx,ny],|i,j| [x,y,depth],color)? or scene.shape(noema_cli::ir::Shape::Grid{size,vertices,normals,vertex_colors},color). Smaller depth is nearer. color is [u8;4].
## contours
Skip isolines unless requested or comparing equal values. For a projected noema_cli::ir::Shape (Grid, LitMesh or Mesh), call let paths = mesh.surface_contours(&values, &[0.2,0.4,0.6])?; before scene.shape(mesh, color). Use one finite scalar per vertex and strictly increasing levels. For each path, scene.shape(path.into_curve(1.5,0.001),[240,245,255,212]); in the same depth pass. Bias uses depth units. SurfacePoint.edge and fraction map the same crossing to a 2D inset. No threshold coloring of vertices.
## assets
let (labels,bg) = f.resources(|params| Ok((Labels::new(&[("p","P",32.)],&[])?, Image::rgba([1,1],vec![[11,16,32,255]])?)))?;
Image::png(bytes)? decodes in-memory PNG bytes. Use f.png("bg.png")? for assets/<module>/bg.png. One immutable Send+Sync bundle per loaded chapter. No time-dependent state. Image::from_scalar([w,h],&values,|v| color)? takes row-major f64. PointBatch::new(radius,vec![([x,y],color)])? uses logical screen points. Color is straight [u8;4].
## text
let labels=Labels::new(&[("p","P",32.)],&[("eq","x^2",34.)])?.with_number("v",32.,3,true,"m/s")?;
let [w,h]=labels.size("eq")?;
let mut c=Canvas::with_labels(view,&labels);
let rect=c.text_at("eq",[800.,100.],[0.5,0.5],1.,color)?;
Screen anchor fractions [0,0] top left, [0.5,0.5] center, [1,1] bottom right. Reuses layout and reserves the scaled bounds for later labels.
c.number("v",value,[800.,80.],color)? uses fixed decimal x and top y in screen units. Precision 0..15, signed controls plus. Use c.reserve([x,y,w,h]) before c.label("p",world_point,color)?. For stable slots use labels.plan(&[("slot","p",bounds)],&reserved)? once and c.planned_label(&plan,"slot",point,color)?.
## geometry
let view=View::fit([-4.,4.],[-2.,2.],32.)?;
let mut c=Canvas::new(view);
World x right, y up. c.axes(color,2.); c.point([x,y],8.,color); c.line(a,b,color,3.); c.curve([0.,1.],256,|x| [x,x*x],color,3.)?; c.trace(&path,f.q,color,2.); c.tangent(p,slope,half_length,color,2.);
Widths in logical units. view.project(p) maps to screen. view.follow(target,&keep,margin)? and view.blend(to,q) move the view. CameraPlan::new(&[(t,x_range,y_range)],margin)?.at(f.time) returns View.
## params
{"parameters":{"travel":1200},"chapters":[{"id":"a","custom":"intro","seconds":4,"scratch_mib":4,"params":{"start":200,"distance":"$travel"}},{"id":"b","from":"a","set":{"params":{"start":100}}}]}
The starter uses start and distance. Use depends_on for consumed earlier chapters. Variants merge top-level params. Preserve independent checks. Assets belong under assets/<module>/.
## events
let q = f.progress(0.4,1.2)?;
Use chapter seconds in [0,f.seconds]. Returns 0 before start, 1 after end. Declare intervals unconditionally. The default draft learns up to 12 on frame zero and samples uncovered transitions when slots remain. Add focus for conditional events and checks for numeric claims.
## components
Use built-ins before Rust. rotation with turns and phase, signal with terms, epicycles with svg and counts, image with grid, pixels and radius, surface with grid and heights, heat with modes, alpha and until or parametric with xyz, u and v. For a scanned surface start with {"kind":"parametric","xyz":["u","v","u^2-v^2"],"u":[-1,1],"v":[-1,1],"seconds":4,"checks":[[2,"z",0,0.000001]]}. Auto camera and evidence use the delivery clock.
## inspect
{"job_id":"…","shots":[{"chapter":"a","at":[0.4,1.2],"metrics":["x"]},{"chapter":"b","at":[0.1],"crop":[80,40,488,488]}]}
Pass shots in draft, edit or inspect. In shots, at mixes chapter seconds and exact zero-based frames, e.g. [0.5,{"frame":16}]. Local draft or preview --shots JSON_ARRAY. Request up to eight named metrics per draft tile only. Default ≤6 tiles, ≤3 times per entry. Explicit local -o sheet.png allows longer lists and ≤60 tiles in 1440×4500. Film coordinates are delivery pixels. Draft uses source. A finished job uses decoded movie frames. Chapter alone reads cached strips.
## trace
Local finish --trace forces fresh encoding with ordered frame timing. Read timing_summary for per-chapter percentiles and timing_file for raw events. A successful trace already delivers the film and can seed an empty delivery cache. Pipe writes include backpressure.
