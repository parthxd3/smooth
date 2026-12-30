//! Telnet: orders between the text, each after a byte of 255.

const IS: u8 = 0;
const SE: u8 = 240;
const SB: u8 = 250;
const WILL: u8 = 251;
const WONT: u8 = 252;
const DO: u8 = 253;
const DONT: u8 = 254;
const IAC: u8 = 255;
const ECHO: u8 = 1;
const GO_ON: u8 = 3;
const KIND: u8 = 24;
const SIZE: u8 = 31;

#[derive(Default)]
enum Reading {
    #[default]
    Text,
    Order,
    Option(u8),
    Part(Vec<u8>),
    PartOrder(Vec<u8>),
}
#[derive(Default)]
pub struct Telnet {
    reading: Reading,
    /// What was agreed on, on their side and on ours. It is only answered when it changes, or two would talk forever.
    theirs: Vec<u8>,
    ours: Vec<u8>,
    size: (u16, u16),
}
impl Telnet {
    pub fn new(cols: usize, rows: usize) -> Telnet {
        Telnet { size: (cols as u16, rows as u16), ..Default::default() }
    }
    /// Whether the other side shows what is typed.
    pub fn echoes(&self) -> bool {
        self.theirs.contains(&ECHO)
    }
    /// The text in it, and what is to be answered.
    pub fn read(&mut self, bytes: &[u8]) -> (Vec<u8>, Vec<u8>) {
        let (mut text, mut back) = (vec![], vec![]);
        for &b in bytes {
            self.reading = match std::mem::take(&mut self.reading) {
                Reading::Text if b == IAC => Reading::Order,
                Reading::Text => {
                    text.push(b);
                    Reading::Text
                }
                Reading::Order => match b {
                    IAC => {
                        text.push(b);
                        Reading::Text
                    }
                    WILL..=DONT => Reading::Option(b),
                    SB => Reading::Part(vec![]),
                    _ => Reading::Text,
                },
                Reading::Option(what) => {
                    self.agree(what, b, &mut back);
                    Reading::Text
                }
                Reading::Part(v) if b == IAC => Reading::PartOrder(v),
                Reading::Part(mut v) => {
                    if v.len() < 1000 {
                        v.push(b);
                    }
                    Reading::Part(v)
                }
                Reading::PartOrder(mut v) => match b {
                    SE => {
                        if v == [KIND, 1] {
                            back.extend([IAC, SB, KIND, IS]);
                            back.extend(b"xterm-256color");
                            back.extend([IAC, SE]);
                        }
                        Reading::Text
                    }
                    IAC => {
                        v.push(b);
                        Reading::Part(v)
                    }
                    _ => Reading::Text,
                },
            };
        }
        (text, back)
    }
    fn agree(&mut self, what: u8, option: u8, back: &mut Vec<u8>) {
        let (list, fine, yes, no) = match what {
            WILL | WONT => (&mut self.theirs, matches!(option, ECHO | GO_ON), DO, DONT),
            _ => (&mut self.ours, matches!(option, GO_ON | KIND | SIZE), WILL, WONT),
        };
        let has = list.contains(&option);
        match (what == WILL || what == DO, fine) {
            (true, true) if !has => {
                list.push(option);
                back.extend([IAC, yes, option]);
                if option == SIZE && what == DO {
                    back.extend(self.sized());
                }
            }
            (true, false) => back.extend([IAC, no, option]),
            (false, _) if has => {
                list.retain(|o| *o != option);
                back.extend([IAC, no, option]);
            }
            _ => {}
        }
    }
    fn sized(&self) -> Vec<u8> {
        let mut v = vec![IAC, SB, SIZE];
        for b in [self.size.0, self.size.1].iter().flat_map(|n| n.to_be_bytes()) {
            v.push(b);
            if b == IAC {
                v.push(b);
            }
        }
        v.extend([IAC, SE]);
        v
    }
    pub fn resize(&mut self, cols: usize, rows: usize) -> Vec<u8> {
        self.size = (cols as u16, rows as u16);
        if self.ours.contains(&SIZE) {
            self.sized()
        } else {
            vec![]
        }
    }
    /// What is typed, as it goes over the line.
    pub fn typed(text: &[u8]) -> Vec<u8> {
        text.iter().flat_map(|b| if *b == IAC { vec![IAC, IAC] } else { vec![*b] }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_sides_agree_and_then_are_quiet() {
        let mut t = Telnet::new(80, 255);
        let (text, back) = t.read(&[b'a', 255, 251, 1, 255, 251, 3, 255, 253, 31, b'b', 255, 255, 255, 253, 39]);
        assert_eq!(text, b"ab\xFF");
        assert_eq!(back, [255, 253, 1, 255, 253, 3, 255, 251, 31, 255, 250, 31, 0, 80, 0, 255, 255, 255, 240, 255, 252, 39]);
        assert!(t.echoes());
        assert!(t.read(&[255, 251, 1, 255, 253, 31]).1.is_empty());
        assert_eq!(t.read(&[255, 252, 1]).1, [255, 254, 1]);
        assert!(!t.echoes());
        assert_eq!(t.resize(100, 30), [255, 250, 31, 0, 100, 0, 30, 255, 240]);
    }
    #[test]
    fn an_order_may_come_in_pieces() {
        let mut t = Telnet::new(80, 24);
        let all = [255, 253, 24, 255, 250, 24, 1, 255, 240, b'x'];
        let (mut text, mut back) = (vec![], vec![]);
        for b in all {
            let r = t.read(&[b]);
            text.extend(r.0);
            back.extend(r.1);
        }
        assert_eq!(text, b"x");
        assert_eq!(back, [&[255, 251, 24, 255, 250, 24, 0][..], b"xterm-256color", &[255, 240]].concat());
        assert_eq!(Telnet::typed(&[1, 255, 2]), [1, 255, 255, 2]);
    }
}
