use super::{Error, Job, Refresh, Result, http::now};
use serde::{Deserialize, de::DeserializeOwned};

const PAGE: usize = 200;
const OVERLAP_MS: i64 = 86_400_000;
const MIN_SINCE: i64 = 1_356_998_400_070;
const MONTHS: usize = 24;

fn parse<T: DeserializeOwned>(text: &str) -> Result<T> {
    serde_json::from_str(text).map_err(|_| Error::InvalidResponse)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Export {
    id: String,
    created_at: i64,
    variant: String,
    status: String,
    pgn: Option<String>,
}

impl Export {
    fn eligible(&self) -> Result<bool> {
        match self.status.as_str() {
            "created" | "started" | "aborted" | "noStart" | "unknownFinish" => Ok(false),
            "mate" | "resign" | "stalemate" | "timeout" | "draw" | "outoftime" | "cheat"
            | "variantEnd" => Ok(self.variant == "standard"),
            _ => Err(Error::InvalidResponse),
        }
    }
}

impl Job<'_> {
    pub(super) async fn lichess(&self, cursor: i64, paging: bool) -> Result<Refresh> {
        let mut report = Refresh::default();
        let mut since = if paging {
            cursor
        } else {
            (cursor - OVERLAP_MS).max(0)
        };
        let until = now().as_millis() as i64;
        for _ in 0..10 {
            let start = if since >= MIN_SINCE {
                format!("since={since}&")
            } else {
                String::new()
            };
            let path = format!(
                "/api/games/user/{}?{start}sort=dateAsc&until={until}&max={PAGE}&finished=true&ongoing=false&pgnInJson=true",
                self.username
            );
            let body = self.get(&path).await?;
            let mut last = since;
            let mut count = 0;
            for line in body.lines().filter(|line| !line.trim().is_empty()) {
                count += 1;
                let row: Export = parse(line)?;
                if count > PAGE || !(last..=until).contains(&row.created_at) {
                    return Err(Error::InvalidResponse);
                }
                last = row.created_at;
                if row.eligible()? {
                    self.save(
                        &row.id,
                        row.pgn.as_deref().ok_or(Error::InvalidResponse)?,
                        &mut report,
                    )
                    .await?;
                } else {
                    report.skipped += 1;
                }
            }
            report.more = count == PAGE;
            if !report.more {
                self.checkpoint(last.max(cursor), false).await?;
                return Ok(report);
            }
            // Inclusive boundary: never jump over games sharing a timestamp.
            if last == since {
                return Err(Error::Limit);
            }
            self.checkpoint(last, true).await?;
            since = last;
        }
        Ok(report)
    }

    pub(super) async fn chess(&self, cursor: i64) -> Result<Refresh> {
        let path = format!("/pub/player/{}/games", self.username.to_ascii_lowercase());
        let index: Archives = parse(&self.get(&format!("{path}/archives")).await?)?;
        if index.archives.len() > 1200 {
            return Err(Error::Limit);
        }
        let mut months = index
            .archives
            .iter()
            .map(|url| month(url, &path))
            .collect::<Result<Vec<_>>>()?;
        months.sort_unstable();
        months.dedup();
        // Revisit the latest archive even after a successful refresh.
        months.retain(|&month| month >= cursor);
        let mut report = Refresh {
            more: months.len() > MONTHS,
            ..Refresh::default()
        };
        if months.is_empty() && cursor == 0 {
            self.checkpoint(0, false).await?;
        }
        for month in months.into_iter().take(MONTHS) {
            let archive = format!("{path}/{}/{:02}", month / 100, month % 100);
            let rows: Archive = parse(&self.get(&archive).await?)?;
            if rows.games.len() > 10_000 {
                return Err(Error::Limit);
            }
            for row in rows.games {
                if row.end_time.unwrap_or_default() == 0 || row.rules != "chess" {
                    report.skipped += 1;
                    continue;
                }
                self.save(
                    &row.id()?,
                    row.pgn.as_deref().ok_or(Error::InvalidResponse)?,
                    &mut report,
                )
                .await?;
            }
            self.checkpoint(month, false).await?;
        }
        Ok(report)
    }
}

#[derive(Deserialize)]
struct Archives {
    archives: Vec<String>,
}

fn month(url: &str, path: &str) -> Result<i64> {
    let prefix = format!("https://api.chess.com{path}/");
    let (year, month) = url
        .to_ascii_lowercase()
        .strip_prefix(&prefix)
        .and_then(|s| s.split_once('/'))
        .filter(|(y, m)| {
            y.len() == 4 && m.len() == 2 && y.bytes().chain(m.bytes()).all(|b| b.is_ascii_digit())
        })
        .and_then(|(y, m)| Some((y.parse::<i64>().ok()?, m.parse::<i64>().ok()?)))
        .filter(|(y, m)| *y >= 2000 && (1..=12).contains(m))
        .ok_or(Error::InvalidResponse)?;
    Ok(year * 100 + month)
}

#[derive(Deserialize)]
struct Archive {
    games: Vec<ArchivedGame>,
}

#[derive(Deserialize)]
struct ArchivedGame {
    url: String,
    rules: String,
    end_time: Option<u64>,
    pgn: Option<String>,
}

impl ArchivedGame {
    fn id(&self) -> Result<String> {
        let (kind, id) = self
            .url
            .strip_prefix("https://www.chess.com/game/")
            .and_then(|s| s.split_once('/'))
            .ok_or(Error::InvalidResponse)?;
        if !matches!(kind, "live" | "daily")
            || id.is_empty()
            || !id.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(Error::InvalidResponse);
        }
        Ok(format!("{kind}-{id}"))
    }
}
