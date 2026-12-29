//! Tries the call ports from this computer, the way someone joining a call would reach them.

use std::net::SocketAddr;
use std::time::Duration;

use serde::Serialize;
use tokio::net::{TcpStream, UdpSocket};

use super::checks::script;
use super::remote::Host;
use super::Problem;

const TCP: u16 = 7881;
const RELAY: u16 = 3478;
const MEDIA: u16 = 7882;
const TRIES: u8 = 3;
const LIMIT: Duration = Duration::from_secs(4);
const COUNT_LIMIT: Duration = Duration::from_secs(45);
/// The fixed number every STUN message carries.
const COOKIE: [u8; 4] = [0x21, 0x12, 0xa4, 0x42];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
    Tcp,
    Udp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Port {
    pub(super) port: u16,
    pub(super) protocol: Protocol,
    pub(super) why: &'static str,
}

/// What the provider's firewall has to let in.
pub(super) const PORTS: [Port; 4] = [
    Port {
        port: 22,
        protocol: Protocol::Tcp,
        why: "SSH, so this computer can look after the server",
    },
    Port {
        port: TCP,
        protocol: Protocol::Tcp,
        why: "Calls on networks that block the ports below",
    },
    Port {
        port: RELAY,
        protocol: Protocol::Udp,
        why: "Finding a way through strict networks",
    },
    Port {
        port: MEDIA,
        protocol: Protocol::Udp,
        why: "Voice, video and screen sharing",
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum State {
    Open,
    Closed,
    /// It can't be told apart from here. This isn't a problem by itself.
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Tried {
    pub(super) port: u16,
    pub(super) protocol: Protocol,
    pub(super) state: State,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub(super) struct CallFacts {
    pub(super) ports: Vec<Tried>,
}

async fn tcp(to: SocketAddr) -> State {
    match tokio::time::timeout(LIMIT, TcpStream::connect(to)).await {
        Ok(Ok(_)) => State::Open,
        _ => State::Closed,
    }
}

/// The smallest question a relay answers: who am I to you?
fn question(id: [u8; 12]) -> [u8; 20] {
    let mut message = [0; 20];
    message[1] = 0x01;
    message[4..8].copy_from_slice(&COOKIE);
    message[8..].copy_from_slice(&id);
    message
}

fn answers(id: [u8; 12], message: &[u8]) -> bool {
    // 0x0101 is a success and 0x0111 an error. Either one shows that the port is open.
    message.len() >= 20
        && message[0] == 0x01
        && matches!(message[1], 0x01 | 0x11)
        && message[4..8] == COOKIE
        && message[8..20] == id
}

async fn sender(to: SocketAddr) -> std::io::Result<UdpSocket> {
    let from = if to.is_ipv4() {
        SocketAddr::from(([0, 0, 0, 0], 0))
    } else {
        SocketAddr::from(([0_u16; 8], 0))
    };
    let socket = UdpSocket::bind(from).await?;
    socket.connect(to).await?;
    Ok(socket)
}

async fn relay(to: SocketAddr, wait: Duration) -> State {
    for _ in 0..TRIES {
        let Ok(socket) = sender(to).await else {
            return State::Unknown;
        };
        let id: [u8; 12] = rand::random();
        if socket.send(&question(id)).await.is_err() {
            continue;
        }
        let mut heard = [0; 512];
        if let Ok(Ok(size)) = tokio::time::timeout(wait, socket.recv(&mut heard)).await {
            if answers(id, &heard[..size]) {
                return State::Open;
            }
        }
    }
    State::Closed
}

/// How many new senders Docker has let through to a port. None when the server can't say.
async fn counted(host: &Host, port: u16) -> Option<u64> {
    let body = format!(
        "say \"count=$(admin iptables -t nat -nvxL DOCKER 2>/dev/null | awk '/udp dpt:{port} / {{ n += $1; seen = 1 }} END {{ if (seen) print n }}')\""
    );
    let ran = host
        .run(&script(&body), None, COUNT_LIMIT, &mut |_| {})
        .await
        .ok()?;
    ran.word("count")?.trim().parse().ok()
}

/// Nothing answers on this port outside a call, so the server's own count says whether a few packets arrived.
async fn media(host: &Host, to: SocketAddr) -> State {
    let Some(before) = counted(host, to.port()).await else {
        return State::Unknown;
    };
    for _ in 0..TRIES {
        if let Ok(socket) = sender(to).await {
            let _ = socket.send(&question(rand::random())).await;
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    match counted(host, to.port()).await {
        Some(after) if after > before => State::Open,
        Some(_) => State::Closed,
        None => State::Unknown,
    }
}

async fn address_of(host: &str) -> Option<std::net::IpAddr> {
    let found: Vec<SocketAddr> = tokio::net::lookup_host((host, 0)).await.ok()?.collect();
    // The call ports are told to people as an IPv4 address.
    found
        .iter()
        .find(|address| address.is_ipv4())
        .or(found.first())
        .map(SocketAddr::ip)
}

pub(super) async fn ports(host: &Host) -> (CallFacts, Vec<Problem>) {
    let Some(ip) = address_of(host.host()).await else {
        return (
            CallFacts::default(),
            vec![Problem::new(
                format!("Misty can\u{2019}t find {}.", host.host()),
                "Check the address and this computer\u{2019}s internet connection, then try again.",
            )],
        );
    };
    let (tcp, relay, media) = tokio::join!(
        tcp((ip, TCP).into()),
        relay((ip, RELAY).into(), LIMIT),
        media(host, (ip, MEDIA).into()),
    );
    let of = |port, protocol, state| Tried {
        port,
        protocol,
        state,
    };
    let facts = CallFacts {
        ports: vec![
            of(TCP, Protocol::Tcp, tcp),
            of(RELAY, Protocol::Udp, relay),
            of(MEDIA, Protocol::Udp, media),
        ],
    };
    let problems = problem(&facts).into_iter().collect();
    (facts, problems)
}

fn problem(facts: &CallFacts) -> Option<Problem> {
    let name = |tried: &Tried| match tried.protocol {
        Protocol::Tcp => format!("TCP {}", tried.port),
        Protocol::Udp => format!("UDP {}", tried.port),
    };
    let closed: Vec<String> = facts
        .ports
        .iter()
        .filter(|tried| tried.state == State::Closed)
        .map(name)
        .collect();
    if closed.is_empty() {
        return None;
    }
    let all = closed.len() == facts.ports.len();
    Some(Problem::new(
        format!(
            "Misty couldn\u{2019}t get through on {}.",
            closed.join(", ")
        ),
        if all {
            "Open these ports to everyone in your provider\u{2019}s firewall, and check that the server is installed and running. If they are open, this computer\u{2019}s own network may block them, so try from another one."
        } else {
            "Open these ports to everyone in your provider\u{2019}s firewall. If they are open, this computer\u{2019}s own network may block them, so try from another one."
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(states: [State; 3]) -> CallFacts {
        let ports = [
            (TCP, Protocol::Tcp),
            (RELAY, Protocol::Udp),
            (MEDIA, Protocol::Udp),
        ];
        CallFacts {
            ports: ports
                .into_iter()
                .zip(states)
                .map(|((port, protocol), state)| Tried {
                    port,
                    protocol,
                    state,
                })
                .collect(),
        }
    }

    #[tokio::test]
    async fn a_tcp_port_is_open_only_while_something_listens() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let to = listener.local_addr().unwrap();
        assert_eq!(tcp(to).await, State::Open);
        drop(listener);
        assert_eq!(tcp(to).await, State::Closed);
    }

    #[tokio::test]
    async fn a_relay_is_open_when_it_answers_the_question_it_was_asked() {
        let relay_socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let to = relay_socket.local_addr().unwrap();
        tokio::spawn(async move {
            let mut heard = [0; 64];
            let mut asked = 0;
            while let Ok((size, from)) = relay_socket.recv_from(&mut heard).await {
                asked += 1;
                let mut answer = heard[..size].to_vec();
                answer[0] = 0x01;
                // The first answer is for someone else's question.
                if asked == 1 {
                    answer[19] ^= 0xff;
                }
                let _ = relay_socket.send_to(&answer, from).await;
            }
        });
        assert_eq!(relay(to, Duration::from_secs(2)).await, State::Open);
        let silent = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let to = silent.local_addr().unwrap();
        assert_eq!(relay(to, Duration::from_millis(30)).await, State::Closed);
    }

    #[test]
    fn names_the_closed_ports_and_leaves_the_unsure_ones_out() {
        assert!(problem(&at([State::Open, State::Open, State::Unknown])).is_none());
        let found = problem(&at([State::Open, State::Closed, State::Closed])).unwrap();
        assert!(found.what.contains("UDP 3478, UDP 7882") && !found.what.contains("7881"));
        assert!(found.fix.contains("firewall"));
    }

    #[test]
    fn the_screen_gets_plain_words() {
        let shown = serde_json::to_value(at([State::Open, State::Closed, State::Unknown])).unwrap();
        assert_eq!(
            shown["ports"][2],
            serde_json::json!({ "port": 7882, "protocol": "udp", "state": "unknown" })
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn the_servers_own_count_says_whether_packets_arrived() {
        let server = crate::project::server_wizard::remote::tests::FakeServer::new();
        let host = server.host().await;
        server.program("id", "echo 0\n");
        server.program("iptables", "exit 1\n");
        let to: SocketAddr = "127.0.0.1:7882".parse().unwrap();
        assert_eq!(media(&host, to).await, State::Unknown);
        let rule = "0 DNAT udp -- !br-1 * 0.0.0.0/0 0.0.0.0/0 udp dpt:7882 to:172.18.0.5:7882";
        server.program("iptables", &format!("echo '5 {rule}'\n"));
        assert_eq!(media(&host, to).await, State::Closed);
        // Each look finds one more packet than the last.
        let count = server.dir.path().join("count");
        server.program(
            "iptables",
            &format!(
                "echo x >> '{0}'\necho \"$(wc -l < '{0}' | tr -d ' ') {rule}\"\n",
                count.display()
            ),
        );
        assert_eq!(media(&host, to).await, State::Open);
    }
}
