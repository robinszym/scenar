//! `scenar`: edits a shared story from the command line while others write
//! in it in their browsers.
//!
//!     scenar pull <link> <file.json>   the story, as JSON, into the file
//!     scenar push <link> <file.json>   the file's changes, onto the story
//!     scenar new <server> [file]       a new shared story, blank or from a .json or .fountain file
//!     scenar fill <link> <file>        the story replaced by a .json or .fountain file
//!
//! `pull` keeps beside the file, as `<file>.base`, the document it read.
//! `push` replays the file's changes on that document, not on the latest
//! one, so the update it sends holds only what the file changed, and the
//! server merges it with what the others wrote meanwhile, as it merges two
//! browsers. Then it pulls again.
//!
//! The transport is `curl`, found on macOS, Linux and Windows 10+.

use std::process::{Command, ExitCode};

use scenar::model::Story;
use scenar::shared::Shared;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let run = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["pull", link, file] => pull(link, file),
        ["push", link, file] => push(link, file),
        ["new", server, file] => new(server, Some(file)),
        ["new", server] => new(server, None),
        ["fill", link, file] => fill(link, file),
        _ => Err("usage : scenar pull|push <lien> <fichier.json>, scenar new <serveur> [fichier], scenar fill <lien> <fichier>".into()),
    };
    match run {
        Ok(said) => {
            println!("{said}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("scenar : {e}");
            ExitCode::FAILURE
        }
    }
}

/// The address of the story's document on its server, from its link, such
/// as `https://scenar.cheapmo.ch/k3PqZ8mWv2LxR7aT`.
fn doc_url(link: &str) -> Result<String, String> {
    let link = link.trim().trim_end_matches('/');
    let (origin, id) = link.rsplit_once('/').ok_or("lien sans identifiant")?;
    if id.len() != 16 || !id.bytes().all(|b| b.is_ascii_alphanumeric()) || !web(origin) {
        return Err(format!("« {link} » n'est pas un lien de scénario partagé"));
    }
    Ok(format!("{origin}/api/stories/{id}/doc"))
}

/// Whether `address` is a web address, and so cannot pass for an option of curl.
fn web(address: &str) -> bool {
    address.starts_with("http://") || address.starts_with("https://")
}

/// Runs curl, sending `body` if any, and answers the response body.
fn curl(url: &str, body: Option<&str>) -> Result<Vec<u8>, String> {
    let mut cmd = Command::new("curl");
    cmd.args(["-sS", "--fail-with-body", url]);
    if let Some(path) = body {
        cmd.args(["-H", "Content-Type: application/octet-stream", "--data-binary", &format!("@{path}")]);
    }
    let out = cmd.output().map_err(|e| format!("curl introuvable : {e}"))?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr).trim().to_string() + &String::from_utf8_lossy(&out.stdout);
        if why.contains("401") || why.contains("sign in") {
            return Err("ce serveur demande d'être connecté pour créer un scénario : crée-le dans le navigateur, puis `scenar fill <lien> <fichier>`".into());
        }
        return Err(format!("le serveur a refusé : {why}"));
    }
    Ok(out.stdout)
}

fn base(file: &str) -> String {
    format!("{file}.base")
}

fn pull(link: &str, file: &str) -> Result<String, String> {
    let bytes = curl(&doc_url(link)?, None)?;
    let shared = Shared::default();
    shared.apply(&bytes).map_err(|e| format!("document illisible : {e}"))?;
    let story = shared.read();
    std::fs::write(file, story.to_json()).map_err(|e| e.to_string())?;
    std::fs::write(base(file), &bytes).map_err(|e| e.to_string())?;
    Ok(format!("« {} » → {file}", story.title))
}

fn push(link: &str, file: &str) -> Result<String, String> {
    let url = doc_url(link)?;
    let json = std::fs::read_to_string(file).map_err(|e| format!("{file} : {e}"))?;
    let mine = Story::from_json(&json)?;
    let read = std::fs::read(base(file)).map_err(|_| format!("pas de {} : fais d'abord scenar pull", base(file)))?;
    let shared = Shared::default();
    shared.apply(&read).map_err(|e| format!("{} illisible : {e}", base(file)))?;
    let Some(update) = shared.write(&mine) else {
        return pull(link, file).map(|s| format!("rien à envoyer ; {s}"));
    };
    let sent = format!("{file}.update");
    std::fs::write(&sent, &update).map_err(|e| e.to_string())?;
    let posted = curl(&url, Some(&sent));
    _ = std::fs::remove_file(&sent);
    posted?;
    // The base now holds what was sent, so that a push after a failed pull does not send it twice.
    std::fs::write(base(file), shared.encode()).map_err(|e| e.to_string())?;
    pull(link, file).map(|s| format!("envoyé ; {s}"))
}

/// A .json or .fountain file, read as a story.
fn read_story(file: &str) -> Result<Story, String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{file} : {e}"))?;
    if file.ends_with(".json") { Story::from_json(&text) } else { Ok(Story::from_fountain(&text, false)) }
}

/// Replaces the story at `link` by the file's, as a push of it would.
fn fill(link: &str, file: &str) -> Result<String, String> {
    let story = read_story(file)?;
    let tmp = std::env::temp_dir().join(format!("scenar-fill-{}.json", std::process::id()));
    let tmp = tmp.to_str().ok_or("dossier temporaire illisible")?.to_string();
    pull(link, &tmp)?;
    let mut now = Story::from_json(&std::fs::read_to_string(&tmp).map_err(|e| e.to_string())?)?;
    now.title = story.title;
    now.acts = story.acts;
    std::fs::write(&tmp, now.to_json()).map_err(|e| e.to_string())?;
    let pushed = push(link, &tmp);
    _ = std::fs::remove_file(&tmp);
    _ = std::fs::remove_file(base(&tmp));
    pushed.map(|_| link.to_string())
}

fn new(server: &str, file: Option<&str>) -> Result<String, String> {
    if !web(server) {
        return Err(format!("« {server} » n'est pas l'adresse d'un serveur (http://… ou https://…)"));
    }
    let story = match file {
        None => Story::blank(),
        Some(file) => read_story(file)?,
    };
    let sent = std::env::temp_dir().join(format!("scenar-{}.update", std::process::id()));
    let sent = sent.to_str().ok_or("dossier temporaire illisible")?.to_string();
    std::fs::write(&sent, Shared::of(&story).encode()).map_err(|e| e.to_string())?;
    let posted = curl(&format!("{}/api/stories", server.trim_end_matches('/')), Some(&sent));
    _ = std::fs::remove_file(&sent);
    let id = String::from_utf8_lossy(&posted?).trim().to_string();
    Ok(format!("{}/{id}", server.trim_end_matches('/')))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_name_their_document() {
        assert_eq!(
            doc_url("http://localhost:8093/UW3qsB5GNpbZ6agt/").unwrap(),
            "http://localhost:8093/api/stories/UW3qsB5GNpbZ6agt/doc"
        );
        assert!(doc_url("http://localhost:8093/").is_err());
        assert!(doc_url("UW3qsB5GNpbZ6agt").is_err());
        assert!(doc_url("--output=/tmp/x://a/ABCDEFGHIJKLMNOP").is_err());
    }

    /// What `push` relies on: a change replayed on the document as it was
    /// pulled merges with one made meanwhile, and neither is lost.
    #[test]
    fn a_push_from_an_old_base_keeps_the_others_changes() {
        let server = Shared::of(&scenar::example::kerlaz());
        let base = server.encode();
        // Someone renames the story meanwhile.
        let mut theirs = server.read();
        theirs.title = "Leur titre".into();
        server.write(&theirs).unwrap();
        // The file, pulled from the base, changes the first beat.
        let pulled = Shared::default();
        pulled.apply(&base).unwrap();
        let mut mine = pulled.read();
        mine.acts[0].children[0].children[0].text.push_str(" Ajout.");
        server.apply(&pulled.write(&mine).unwrap()).unwrap();
        let now = server.read();
        assert_eq!(now.title, "Leur titre");
        assert!(now.acts[0].children[0].children[0].text.ends_with(" Ajout."));
    }
}
