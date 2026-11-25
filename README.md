# Cross CAN

Provides a cross-platform CAN socket for interacting with open CAN connections in rust.

## CAN on macOS and Linux

Use `crosscan::socket::Socket` for classic CAN and CAN FD. On Linux, pass a
SocketCAN interface name such as `can0` or `vcan0` to use native CAN, including
kernel filters and receive timestamps.

On macOS and Linux, two processes can exchange CAN frames over UDP. Open
`udp://127.0.0.1:5007@127.0.0.1:5008` on one end and reverse the addresses on
the other. UDP receives only from the configured peer and applies filters in
software. It represents a point-to-point link with no bus arbitration,
hardware acknowledgements or receive timestamps. Use a CAN-to-UDP bridge to
reach physical CAN hardware.

Each datagram contains a little-endian 32-bit identifier word followed by the
payload. Bit 31 marks an extended ID, bit 29 marks FD and bit 30 marks bit rate
switching when FD is set. Classic data frames use just bit 31 and the ID, and
can interoperate with classic-only bridges that use the same layout. The
async `mac_can::MacCan` implements `CanInterface` for classic data frames.


## License
Cyder Stream is licensed under either of

    Apache License, Version 2.0 (LICENSE-APACHE or http://www.apache.org/licenses/LICENSE-2.0)
    MIT license (LICENSE-MIT or http://opensource.org/licenses/MIT)

at your option.


## Contribution
Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
