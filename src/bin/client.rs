use clap::Parser;
use serde_json::{Value, json};

use std::error::Error;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::time::Duration;

/// Client for the threshold mix network.
#[derive(Parser)]
struct Args {
    #[arg(long, default_value = "127.0.0.1")]
    host: String,

    #[arg(long, default_value_t = 9000)]
    port: u16,

    #[arg(long)]
    name: String,

    #[arg(
        long,
        required = true,
        num_args = 2,
        value_names = ["RECIPIENT", "BODY"]
    )]
    send: Vec<String>,
}

// Sends a message and reads the server response.
fn send_message(args: &Args) -> Result<Value, Box<dyn Error>> {
    let mut stream = TcpStream::connect((args.host.as_str(), args.port))?;

    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;

    let message = json!({
        "type": "send",
        "from": args.name,
        "to": args.send[0],
        "body": args.send[1],
    });

    writeln!(stream, "{}", message)?;
    stream.flush()?;

    let mut reader = BufReader::new(stream);
    let mut response = String::new();

    if reader.read_line(&mut response)? == 0 {
        return Err("Server closed the connection".into());
    }

    Ok(serde_json::from_str(&response)?)
}

fn main() -> Result<(), Box<dyn Error>> {
    let args = Args::parse();

    let response = send_message(&args)?;

    match response.get("type").and_then(Value::as_str) {
        Some("ok") => {
            println!("Message sent successfully.");
            Ok(())
        }

        Some("error") => Err(format!("Server error: {}", response).into()),

        _ => Err("Unexpected server response".into()),
    }
}
