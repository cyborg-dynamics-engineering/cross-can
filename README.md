# Cross CAN

Provides a cross-platform CAN socket for interacting with open CAN connections in rust.


## macOS

Start a local cyder-can-utils 0.2.x server, for example
`canserver gsusb --name can0 --bitrate 500000` for a single adapter on a
500 kbit/s bus. Run `cargo run --example read_frame -- can0` as the same user.

```rust,no_run
use crosscan::{CanInterface, mac_can::MacCan};

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let mut bus = MacCan::open("can0").await?;
    println!("Bitrate: {:?}", bus.get_bitrate().await?);
    println!("{:?}", bus.read_frame().await?);
    Ok(())
}
```

Use `MacCan::open_read_only("can0").await?` or
`MacCan::open_write_only("can0").await?` when only one direction is needed.
The client uses local Unix sockets for frames and configuration.

## Sharing a canserver channel on Windows and macOS

With a multi-client build of cyder-can-utils, open a separate `WindowsCan`
or `MacCan` for each consumer. Each reader sees the same live bus frames
in order. Writers share one transmit queue and preserve order within each
connection. A successful write does not guarantee a bus acknowledgement
or a local echo.

A reader that fills its 4,096-frame queue is disconnected. Treat EOF or a
read error as a gap and reopen the channel to resume live reception.

On both platforms, use `connect_reader(channel).await` or
`connect_writer(channel).await` for a single direction, or `open(channel).await`
for both. These calls check the server configuration and wait up to three
seconds for connection admission. A server advertising `admission: true`
returns `WouldBlock` when all 128 slots in a direction are occupied. Clients
use the legacy endpoints with older 0.2.x servers. Windows synchronous one-way
opens retain immediate legacy behaviour and can return `ERROR_PIPE_BUSY`.

`read_frame()` can be cancelled by a timeout or `tokio::select!` and resumed
on the same connection. An interrupted write closes the writer because it may
have sent a partial record. Reconnect before sending another frame. Avoid
automatically retrying the previous write because its delivery is uncertain.

Use 1–40 ASCII letters, digits, hyphens or underscores. Names ignore ASCII
case. `can-a` and `can_a` are distinct. Upgrade both sides for names ending
in `_config` or Windows names containing hyphens.

The Windows v1 service API below is separate.

## Windows interface service client

The `protocol` module defines the portable Windows CAN service v1 wire format.
On Windows, `service::ServiceClient` connects to a running `cyder-can-utils`
interface broker with independent receive queues, filters, transmit echo,
status, and configuration controls. The existing async `CanInterface` and
legacy `WindowsCan` APIs are retained.

```rust,no_run
use crosscan::{protocol::{Command, Subscription}, service::ServiceClient};

# async fn example() -> std::io::Result<()> {
let mut bus = ServiceClient::connect("can0", Subscription::default()).await?;
let control = bus.control();
let status = control.request(Command::Status).await?;
println!("{status:?}");
let event = bus.next_event().await?;
println!("{event:?}; local drops={}", bus.local_drops());
# Ok(()) }
```

See the [protocol and lifecycle guide](docs/client-protocol-v1.md) and the
[Python example](examples/service_client.py). Server integration tests live in
the companion [cyder-can-utils repository](https://github.com/Cyborg-Dynamics-Engineering/cyder-can-utils).

## License
Cyder Stream is licensed under either of

    Apache License, Version 2.0 (LICENSE-APACHE or http://www.apache.org/licenses/LICENSE-2.0)
    MIT license (LICENSE-MIT or http://opensource.org/licenses/MIT)

at your option.


## Contribution
Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
