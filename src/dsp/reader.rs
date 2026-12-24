use super::Frame;
use rtrb::Consumer;

pub struct Reader {
    pub(super) rx: Consumer<Frame>,
    hist: [Frame; 4],
    pos: f64,
    nominal: f64,
    step: f64,
    pub(super) target: f64,
    max_target: f64,
    fill: f64,
    priming: bool,
    pub underruns: u32,
}

impl Reader {
    pub fn new(rx: Consumer<Frame>, in_rate: u32, out_rate: u32) -> Self {
        let nominal = in_rate as f64 / out_rate as f64;
        let target = in_rate as f64 * 0.020;
        Self {
            rx,
            hist: [[0.0; 2]; 4],
            pos: 0.0,
            nominal,
            step: nominal,
            target,
            max_target: in_rate as f64 * 0.150,
            fill: target,
            priming: true,
            underruns: 0,
        }
    }

    pub fn begin_block(&mut self, frames: usize) {
        let needed = frames as f64 * self.nominal;
        self.target = self.target.max(needed * 1.5);
        let available = self.rx.slots() as f64;

        if self.priming {
            if available < self.target {
                return;
            }
            self.priming = false;
            self.fill = self.target;
        }
        if available > self.target * 4.0 {
            let excess = (available - self.target) as usize;
            if let Ok(chunk) = self.rx.read_chunk(excess) {
                chunk.commit_all();
            }
            self.fill = self.target;
        } else {
            self.fill += (available - self.fill) * 0.05;
        }
        let error = (self.fill - self.target) / self.target;
        self.step = self.nominal * (1.0 + (error * 0.01).clamp(-0.005, 0.005));
    }

    pub fn next(&mut self) -> Frame {
        if self.priming {
            return [0.0; 2];
        }
        self.pos += self.step;
        while self.pos >= 1.0 {
            match self.rx.pop() {
                Ok(frame) => {
                    self.hist.rotate_left(1);
                    self.hist[3] = frame;
                    self.pos -= 1.0;
                }
                Err(_) => {
                    self.underruns += 1;
                    self.priming = true;
                    self.target = (self.target * 1.25).min(self.max_target);
                    self.hist = [[0.0; 2]; 4];
                    self.pos = 0.0;
                    return [0.0; 2];
                }
            }
        }
        let t = self.pos as f32;
        let [a, b, c, d] = self.hist;
        std::array::from_fn(|i| hermite(a[i], b[i], c[i], d[i], t))
    }
}

fn hermite(a: f32, b: f32, c: f32, d: f32, t: f32) -> f32 {
    let c1 = 0.5 * (c - a);
    let c2 = a - 2.5 * b + 2.0 * c - 0.5 * d;
    let c3 = 0.5 * (d - a) + 1.5 * (b - c);
    ((c3 * t + c2) * t + c1) * t + b
}
