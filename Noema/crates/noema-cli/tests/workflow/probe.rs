use noema_cli::native::{Frame,Measurements};
pub fn measure(f:&Frame<'_>)->Result<Measurements,String>{
    Ok(Measurements::from([("q".into(),f.q)]))
}
pub fn draw(f:&Frame<'_>,buf:&mut [u8])->Result<Measurements,String>{
    buf.fill(255);
    measure(f)
}
