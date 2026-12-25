//! Tries a real key on the owner's own PC. It saves nothing and prints only
//! field names, so the output shows how Garmin's answers are built, not what
//! was measured.

use salus_garmin::{
    client::Client,
    endpoint::{Endpoint, Window},
    extract::{field_names, readings},
};
use time::{Duration, OffsetDateTime};
use zeroize::Zeroizing;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("This asks Garmin for your last days of data and prints field names only.");
    println!("Nothing is saved. Your key is not shown while you type it.\n");
    let key = Zeroizing::new(rpassword::prompt_password("Garmin Personal API key: ")?);
    let mut client = Client::new(Zeroizing::new(key.trim().to_owned()));
    let yesterday = OffsetDateTime::now_utc().date() - Duration::days(1);
    for e in Endpoint::ALL {
        let days = e.max_days().min(7);
        let window = Window {
            from: yesterday - Duration::days(days - 1),
            to: yesterday,
        };
        println!("\n== {} ==", e.name());
        match client.get(&e.path(window)) {
            Ok(body) if body.is_empty() => println!("No data."),
            Ok(body) => {
                let json = serde_json::from_slice(&body)?;
                let found = readings(e, &json).len();
                println!("Salus recognised {found} values. Fields:");
                field_names(&json).iter().for_each(|n| println!("  {n}"));
            }
            Err(err) => println!("{err}"),
        }
    }
    Ok(())
}
