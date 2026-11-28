//! UDP Socket handling with non-blocking I/O

use std::net::{SocketAddr, UdpSocket, ToSocketAddrs};
use std::io::{self, ErrorKind};
use std::time::Duration;

use crate::network::packet::{NetworkPacket, PacketHeader, PacketBuffer, PacketType, AudioTriggerType};
use crate::network::EntityState;
use crate::network::config::*;
use cgmath::Vector3;

/// UDP socket wrapper for game networking
pub struct GameSocket {
    socket: UdpSocket,
    buffer: PacketBuffer,
    remote_addr: Option<SocketAddr>,
    local_addr: SocketAddr,
    recv_buffer: [u8; MAX_PACKET_SIZE],
}

impl GameSocket {
    /// Create a new game socket bound to the given address
    pub fn bind<A: ToSocketAddrs>(addr: A) -> io::Result<Self> {
        let socket = UdpSocket::bind(addr)?;
        socket.set_nonblocking(true)?;
        let local_addr = socket.local_addr()?;
        Ok(Self {
            socket,
            buffer: PacketBuffer::new(),
            remote_addr: None,
            local_addr,
            recv_buffer: [0u8; MAX_PACKET_SIZE],
        })
    }

    /// Connect to a remote address (sets default send target)
    pub fn connect<A: ToSocketAddrs>(&mut self, addr: A) -> io::Result<()> {
        let addr = addr.to_socket_addrs()?.next().ok_or_else(|| {
            io::Error::new(ErrorKind::InvalidInput, "No address resolved")
        })?;
        self.socket.connect(addr)?;
        self.remote_addr = Some(addr);
        Ok(())
    }

    /// Set the remote address without connecting
    pub fn set_remote_addr(&mut self, addr: SocketAddr) {
        self.remote_addr = Some(addr);
    }

    /// Get the local address
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Get the remote address
    pub fn remote_addr(&self) -> Option<SocketAddr> {
        self.remote_addr
    }

    /// Send a packet to the remote address
    pub fn send_packet(&mut self, packet: &NetworkPacket) -> io::Result<usize> {
        let data = packet.serialize();
        if let Some(addr) = self.remote_addr {
            self.socket.send_to(&data, addr)
        } else {
            Err(io::Error::new(ErrorKind::NotConnected, "No remote address set"))
        }
    }

    /// Send a packet to a specific address
    pub fn send_packet_to(&mut self, packet: &NetworkPacket, addr: SocketAddr) -> io::Result<usize> {
        let data = packet.serialize();
        self.socket.send_to(&data, addr)
    }

    /// Receive a packet (non-blocking)
    pub fn recv_packet(&mut self) -> io::Result<Option<(NetworkPacket, SocketAddr)>> {
        match self.socket.recv_from(&mut self.recv_buffer) {
            Ok((size, addr)) => {
                if let Some(packet) = NetworkPacket::deserialize(&self.recv_buffer[..size]) {
                    // Update remote address if not set
                    if self.remote_addr.is_none() {
                        self.remote_addr = Some(addr);
                    }
                    Ok(Some((packet, addr)))
                } else {
                    Ok(None)
                }
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Send an entity state update
    pub fn send_entity_state(&mut self, state: &EntityState) -> io::Result<usize> {
        let packet = NetworkPacket::entity_state(state);
        self.send_packet(&packet)
    }

    /// Send a delta snapshot
    pub fn send_delta_snapshot(&mut self, entities: &[EntityState], base_sequence: u32) -> io::Result<usize> {
        let packet = NetworkPacket::delta_snapshot(entities, base_sequence);
        self.send_packet(&packet)
    }

    /// Send an audio trigger
    pub fn send_audio_trigger(&mut self, trigger_type: AudioTriggerType, position: Vector3<f32>, intensity: f32) -> io::Result<usize> {
        let packet = NetworkPacket::audio_trigger(trigger_type, position, intensity);
        self.send_packet(&packet)
    }

    /// Send a ping packet
    pub fn send_ping(&mut self) -> io::Result<usize> {
        let packet = NetworkPacket::new(PacketType::Ping, self.buffer.next_sequence(), 0, 0, vec![]);
        self.send_packet(&packet)
    }

    /// Send a pong packet in response to ping
    pub fn send_pong(&mut self, sequence: u32) -> io::Result<usize> {
        let packet = NetworkPacket::new(PacketType::Pong, self.buffer.next_sequence(), sequence, 0, vec![]);
        self.send_packet(&packet)
    }

    /// Get mutable reference to packet buffer for reliability management
    pub fn buffer_mut(&mut self) -> &mut PacketBuffer {
        &mut self.buffer
    }

    /// Get reference to packet buffer
    pub fn buffer(&self) -> &PacketBuffer {
        &self.buffer
    }

    /// Process incoming packets and handle acknowledgments
    pub fn process_incoming(&mut self) -> io::Result<Vec<(NetworkPacket, SocketAddr)>> {
        let mut packets = Vec::new();
        loop {
            match self.recv_packet()? {
                Some((packet, addr)) => {
                    // Handle ack/nack in packet header
                    self.buffer.process_ack(packet.header.ack_sequence, packet.header.ack_bitfield);
                    packets.push((packet, addr));
                }
                None => break,
            }
        }
        Ok(packets)
    }

    /// Resend unacknowledged packets
    pub fn resend_unacked(&mut self, timeout_ms: u64) -> io::Result<usize> {
        let now = current_timestamp();
        let resend_packets = self.buffer.get_resend_packets(now, timeout_ms);
        let mut sent = 0;
        for packet in resend_packets {
            if let Some(addr) = self.remote_addr {
                self.socket.send_to(&packet.serialize(), addr)?;
                sent += 1;
            }
        }
        Ok(sent)
    }
}

/// Client-side socket for connecting to a server
pub struct ClientSocket {
    socket: GameSocket,
    server_addr: SocketAddr,
    connected: bool,
    client_id: u32,
}

impl ClientSocket {
    pub fn new<A: ToSocketAddrs>(server_addr: A, local_addr: A) -> io::Result<Self> {
        let server_addr = server_addr.to_socket_addrs()?.next().ok_or_else(|| {
            io::Error::new(ErrorKind::InvalidInput, "Invalid server address")
        })?;
        let mut socket = GameSocket::bind(local_addr)?;
        socket.connect(server_addr)?;
        Ok(Self {
            socket,
            server_addr,
            connected: false,
            client_id: 0,
        })
    }

    pub fn connect(&mut self) -> io::Result<()> {
        let packet = NetworkPacket::new(
            PacketType::Connect,
            self.socket.buffer_mut().next_sequence(),
            0,
            0,
            vec![],
        );
        self.socket.send_packet(&packet)?;
        Ok(())
    }

    pub fn disconnect(&mut self) -> io::Result<()> {
        let packet = NetworkPacket::new(
            PacketType::Disconnect,
            self.socket.buffer_mut().next_sequence(),
            0,
            0,
            vec![],
        );
        self.socket.send_packet(&packet)?;
        self.connected = false;
        Ok(())
    }

    pub fn update(&mut self) -> io::Result<Vec<NetworkPacket>> {
        // Resend unacked packets
        self.socket.resend_unacked(RESEND_TIMEOUT_MS)?;

        // Process incoming
        let incoming = self.socket.process_incoming()?;
        let mut packets = Vec::new();
        for (packet, _addr) in incoming {
            match packet.header.packet_type {
                t if t == PacketType::Connect as u8 => {
                    // Server accepted connection
                    if packet.payload.len() >= 4 {
                        self.client_id = u32::from_le_bytes([
                            packet.payload[0], packet.payload[1], 
                            packet.payload[2], packet.payload[3]
                        ]);
                    }
                    self.connected = true;
                }
                t if t == PacketType::Disconnect as u8 => {
                    self.connected = false;
                }
                t if t == PacketType::Ping as u8 => {
                    // Respond with pong
                    self.socket.send_pong(packet.header.sequence)?;
                }
                _ => {
                    packets.push(packet);
                }
            }
        }
        Ok(packets)
    }

    pub fn send_input(&mut self, input_data: &[u8]) -> io::Result<usize> {
        let packet = NetworkPacket::new(
            PacketType::Input,
            self.socket.buffer_mut().next_sequence(),
            0,
            0,
            input_data.to_vec(),
        );
        self.socket.send_packet(&packet)
    }

    pub fn is_connected(&self) -> bool {
        self.connected
    }

    pub fn client_id(&self) -> u32 {
        self.client_id
    }

    pub fn socket_mut(&mut self) -> &mut GameSocket {
        &mut self.socket
    }
}

/// Server-side socket for handling multiple clients
pub struct ServerSocket {
    socket: GameSocket,
    clients: std::collections::HashMap<SocketAddr, ClientInfo>,
    next_client_id: u32,
}

#[derive(Debug, Clone)]
pub struct ClientInfo {
    pub id: u32,
    pub addr: SocketAddr,
    pub last_packet_time: u64,
    pub sequence: u32,
    pub acknowledged: u32,
}

impl ServerSocket {
    pub fn new<A: ToSocketAddrs>(addr: A) -> io::Result<Self> {
        let socket = GameSocket::bind(addr)?;
        Ok(Self {
            socket,
            clients: std::collections::HashMap::new(),
            next_client_id: 1,
        })
    }

    pub fn update(&mut self) -> io::Result<Vec<(u32, NetworkPacket)>> {
        let incoming = self.socket.process_incoming()?;
        let mut output = Vec::new();

        for (packet, addr) in incoming {
            let client_id = match packet.header.packet_type {
                t if t == PacketType::Connect as u8 => {
                    // New client connection
                    let client_id = self.next_client_id;
                    self.next_client_id += 1;
                    let client_info = ClientInfo {
                        id: client_id,
                        addr,
                        last_packet_time: current_timestamp(),
                        sequence: 0,
                        acknowledged: 0,
                    };
                    self.clients.insert(addr, client_info.clone());

                    // Send connect response with client ID
                    let mut response = vec![];
                    response.extend_from_slice(&client_id.to_le_bytes());
                    let conn_packet = NetworkPacket::new(
                        PacketType::Connect,
                        self.socket.buffer_mut().next_sequence(),
                        packet.header.sequence,
                        0,
                        response,
                    );
                    self.socket.send_packet_to(&conn_packet, addr)?;
                    client_id
                }
                t if t == PacketType::Disconnect as u8 => {
                    self.clients.remove(&addr);
                    continue;
                }
                t if t == PacketType::Ping as u8 => {
                    let seq = self.socket.buffer_mut().next_sequence();
                    self.socket.send_packet_to(
                        &NetworkPacket::new(
                            PacketType::Pong,
                            seq,
                            packet.header.sequence,
                            0,
                            vec![],
                        ),
                        addr,
                    )?;
                    continue;
                }
                _ => {
                    if let Some(client) = self.clients.get_mut(&addr) {
                        client.last_packet_time = current_timestamp();
                        client.sequence = packet.header.sequence;
                        client.id
                    } else {
                        continue;
                    }
                }
            };
            output.push((client_id, packet));
        }

        // Clean up timed-out clients
        let now = current_timestamp();
        self.clients.retain(|_, client| now.saturating_sub(client.last_packet_time) < 30000);

        Ok(output)
    }

    pub fn broadcast(&mut self, packet: &NetworkPacket) -> io::Result<()> {
        for client in self.clients.values() {
            self.socket.send_packet_to(packet, client.addr)?;
        }
        Ok(())
    }

    pub fn send_to_client(&mut self, client_id: u32, packet: &NetworkPacket) -> io::Result<()> {
        if let Some(client) = self.clients.values().find(|c| c.id == client_id) {
            self.socket.send_packet_to(packet, client.addr)?;
            Ok(())
        } else {
            Err(io::Error::new(ErrorKind::NotFound, "Client not found"))
        }
    }

    pub fn clients(&self) -> &std::collections::HashMap<SocketAddr, ClientInfo> {
        &self.clients
    }

    pub fn socket_mut(&mut self) -> &mut GameSocket {
        &mut self.socket
    }
}

fn current_timestamp() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::SocketAddr;
    use std::str::FromStr;

    #[test]
    fn test_socket_bind() {
        let addr = "127.0.0.1:0".parse::<SocketAddr>().unwrap();
        let socket = GameSocket::bind(addr);
        assert!(socket.is_ok());
    }

    #[test]
    fn test_client_server_addresses() {
        let server = "127.0.0.1:7777".parse::<SocketAddr>().unwrap();
        let client = "127.0.0.1:0".parse::<SocketAddr>().unwrap();
        assert_ne!(server, client);
    }
}