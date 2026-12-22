fn stress(p:&mut Page,id:&str,q:f64){let n=id[1..].parse::<usize>().unwrap();match &id[..1]{
"A"=>draw(p,q,n),
"B"=>p.curve(n-1,A,3.,|v|[90.+1420.*v,450.+220.*(v*TAU*6.+q*TAU).sin()+87.*(v*TAU*13.-q*TAU).cos()]),
"C"=>surface(p,n,&plate(n,3.*q),q*TAU,1.,false,true),
"D"=>{p.cloud=Some(PointBatch::new(1.5,(0..n).map(|i|{let r=365.*((i+1)as f64/n as f64).sqrt();let (s,c)=(i as f64*2.399963+TAU*q*(1.+r/365.)).sin_cos();([800.+r*c,450.+r*s],COL[i%3])}).collect()).unwrap())},
"E"=>{let u=s(q*2.);let v=s(q*2.-1.);for i in 0..12{let x=190.+405.*(i%4)as f64;let y=170.+268.*(i/4)as f64;let n=i+1;let d=65.*(u-v);let c=COL[i%3];p.txt(x-d,y-45.*u,34.,c,&format!("$c_{n} e^(i {n} theta)"),224.);p.txt(x+d,y+58.*u,31.,alpha(W,u-v),&format!("$a_{n} + i b_{n}"),198.);p.txt(x,y+60.,31.,alpha(c,v),&format!("$mat({n},0;0,{n}^2)"),250.)}},
"F"=>picture(p,q,n),
"G"=>{let cols=(n as f64*1.85).sqrt().ceil()as usize;let rows=n.div_ceil(cols);for i in 0..n{let x=50.+1500.*((i%cols)as f64+0.5)/cols as f64;let y=40.+810.*((i/cols)as f64+0.5)/rows as f64;let (a,b)=(TAU*q+i as f64).sin_cos();p.lead([x+27.*a,y+17.+10.*b],x,y-19.,&format!("{:03}",i+1),COL[i%3],1.)}},_=>panic!()}}
