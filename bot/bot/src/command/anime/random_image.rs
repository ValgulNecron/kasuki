use crate::command::context::CommandContext;
use crate::command::embed_content::{CommandFiles, EmbedContent, EmbedsContents};
use crate::helper::get_option::subcommand::get_option_map_string_subcommand;
use anyhow::{Result, anyhow};
use fluent_templates::Loader;
use image::EncodableLayout;
use kasuki_macros::slash_command;
use serenity::all::{CommandInteraction, Context as SerenityContext};
use shared::localization::USABLE_LOCALES;
use uuid::Uuid;

#[slash_command(
	name = "random_image", desc = "Get a random anime image.",
	command_type = SubCommand(parent = "random_anime"),
	contexts = [Guild, BotDm, PrivateChannel],
	install_contexts = [Guild, User],
	args = [(name = "image_type", desc = "Type of the image you want.", arg_type = String, required = true, autocomplete = false,
		choices = [(name = "waifu"), (name = "neko"), (name = "shinobu"), (name = "megumin"), (name = "cuddle"), (name = "cry"), (name = "hug"), (name = "awoo"), (name = "kiss"), (name = "lick"), (name = "pat"), (name = "smug"), (name = "blush"), (name = "smile"), (name = "wave"), (name = "highfive"), (name = "nom"), (name = "bite"), (name = "slap"), (name = "kick"), (name = "happy"), (name = "wink"), (name = "dance")])],
)]
async fn anime_random_image_command(self_: AnimeRandomImageCommand) -> Result<EmbedsContents<'_>> {
	let cx = CommandContext::new(
		self_.get_ctx().clone(),
		self_.get_command_interaction().clone(),
	);

	let map = get_option_map_string_subcommand(&cx.command_interaction);
	let image_type = map
		.get("image_type")
		.ok_or_else(|| anyhow!("No image type specified"))?
		.clone();

	let lang_id = cx.lang_id().await;
	let title = USABLE_LOCALES.lookup(&lang_id, "anime_random_image-title");

	random_sfw_image_content(image_type, title).await
}

/// Where a SFW image type is fetched from, now that waifu.pics is gone.
#[derive(Clone, Copy)]
enum SfwSource {
	/// nekos.best: `results[0].url`.
	NekosBest(&'static str),
	/// otakugifs.xyz: `url`.
	OtakuGifs(&'static str),
	/// Danbooru random post limited to the general rating: `file_url`.
	Danbooru(&'static str),
	/// Nekosia: `image.original.url`.
	Nekosia(&'static str),
}

fn sfw_source(image_type: &str) -> Option<SfwSource> {
	Some(match image_type {
		"shinobu" => SfwSource::Danbooru("oshino_shinobu"),
		"megumin" => SfwSource::Danbooru("megumin"),
		"awoo" => SfwSource::Nekosia("wolfgirl"),
		"lick" => SfwSource::OtakuGifs("lick"),
		"waifu" => SfwSource::NekosBest("waifu"),
		"neko" => SfwSource::NekosBest("neko"),
		"cuddle" => SfwSource::NekosBest("cuddle"),
		"cry" => SfwSource::NekosBest("cry"),
		"hug" => SfwSource::NekosBest("hug"),
		"kiss" => SfwSource::NekosBest("kiss"),
		"pat" => SfwSource::NekosBest("pat"),
		"smug" => SfwSource::NekosBest("smug"),
		"blush" => SfwSource::NekosBest("blush"),
		"smile" => SfwSource::NekosBest("smile"),
		"wave" => SfwSource::NekosBest("wave"),
		"highfive" => SfwSource::NekosBest("highfive"),
		"nom" => SfwSource::NekosBest("nom"),
		"bite" => SfwSource::NekosBest("bite"),
		"slap" => SfwSource::NekosBest("slap"),
		"kick" => SfwSource::NekosBest("kick"),
		"happy" => SfwSource::NekosBest("happy"),
		"wink" => SfwSource::NekosBest("wink"),
		"dance" => SfwSource::NekosBest("dance"),
		_ => return None,
	})
}

/// nekos.best and Danbooru (API and CDN) answer 403 to requests without a User-Agent.
fn http_client() -> &'static reqwest::Client {
	static CLIENT: std::sync::LazyLock<reqwest::Client> = std::sync::LazyLock::new(|| {
		reqwest::Client::builder()
			.user_agent(concat!("kasuki/", env!("CARGO_PKG_VERSION")))
			.build()
			.expect("failed to build the HTTP client")
	});
	&CLIENT
}

async fn fetch_sfw_image_url(source: SfwSource) -> Result<String> {
	let (url, pointer) = match source {
		SfwSource::NekosBest(category) => (
			format!("https://nekos.best/api/v2/{}", category),
			"/results/0/url",
		),
		SfwSource::OtakuGifs(reaction) => (
			format!("https://api.otakugifs.xyz/gif?reaction={}", reaction),
			"/url",
		),
		SfwSource::Danbooru(tag) => (
			format!(
				"https://danbooru.donmai.us/posts/random.json?tags={}+rating:g",
				tag
			),
			"/file_url",
		),
		SfwSource::Nekosia(category) => (
			format!(
				"https://api.nekosia.cat/api/v1/images/{}?rating=safe",
				category
			),
			"/image/original/url",
		),
	};

	let json: serde_json::Value = http_client()
		.get(&url)
		.send()
		.await?
		.error_for_status()?
		.json()
		.await?;

	json.pointer(pointer)
		.and_then(|v| v.as_str())
		.map(str::to_string)
		.ok_or_else(|| anyhow!("No image found"))
}

pub async fn random_sfw_image_content<'a>(
	image_type: String, title: String,
) -> Result<EmbedsContents<'a>> {
	let source =
		sfw_source(&image_type).ok_or_else(|| anyhow!("Unknown image type {}", image_type))?;

	// A Danbooru post can be a video or have no file; try another random one.
	let mut last_error = anyhow!("No image found");
	for _ in 0..3 {
		let attempt = async {
			let image_url = fetch_sfw_image_url(source).await?;
			image_embed(image_url, title.clone()).await
		};
		match attempt.await {
			Ok(embeds) => return Ok(embeds),
			Err(e) => last_error = e,
		}
	}

	Err(last_error)
}

pub async fn random_image_content<'a>(
	image_type: String, title: String, endpoint: &'a str,
) -> Result<EmbedsContents<'a>> {
	let url = format!("https://api.waifu.pics/{}/{}", endpoint, image_type);

	let resp = reqwest::get(&url).await?;

	let json: serde_json::Value = resp.json().await?;

	let image_url = json["url"]
		.as_str()
		.ok_or(anyhow!("No image found"))?
		.to_string();

	image_embed(image_url, title).await
}

async fn image_embed<'a>(image_url: String, title: String) -> Result<EmbedsContents<'a>> {
	let response = http_client()
		.get(&image_url)
		.send()
		.await?
		.error_for_status()?;

	let content_type = response
		.headers()
		.get(reqwest::header::CONTENT_TYPE)
		.and_then(|v| v.to_str().ok())
		.unwrap_or_default();

	let extension = match content_type {
		"image/gif" => "gif",
		"image/png" => "png",
		"image/jpeg" => "jpg",
		"image/webp" => "webp",
		other => return Err(anyhow!("{} is not an image ({})", image_url, other)),
	};

	let bytes = response.bytes().await?;

	let uuid_name = Uuid::new_v4();

	let filename = format!("{}.{}", uuid_name, extension);

	let bytes = bytes.as_bytes().to_vec();
	let file = CommandFiles::new(filename.clone(), bytes);

	let embed_content =
		EmbedContent::new(title).images_url(format!("attachment://{}", filename.clone()));

	let embed_contents = EmbedsContents::new(vec![embed_content]).add_files(vec![file]);

	Ok(embed_contents)
}

#[cfg(test)]
mod tests {
	use super::*;

	const SFW_TYPES: [&str; 23] = [
		"waifu", "neko", "shinobu", "megumin", "cuddle", "cry", "hug", "awoo", "kiss", "lick",
		"pat", "smug", "blush", "smile", "wave", "highfive", "nom", "bite", "slap", "kick",
		"happy", "wink", "dance",
	];

	/// Calls every real image site, so it is ignored by default.
	/// Run with `cargo test -p bot random_image -- --ignored --nocapture`.
	#[tokio::test]
	#[ignore]
	async fn every_sfw_type_returns_an_image() {
		let mut failures = Vec::new();
		for image_type in SFW_TYPES {
			let result = async {
				let source = sfw_source(image_type).ok_or_else(|| anyhow!("no source"))?;
				let url = fetch_sfw_image_url(source).await?;
				let embeds = image_embed(url.clone(), String::new()).await?;
				Ok::<_, anyhow::Error>((url, embeds))
			}
			.await;
			match result {
				Ok((url, _)) => println!("ok   {image_type:<9} {url}"),
				Err(e) => {
					println!("FAIL {image_type:<9} {e:#}");
					failures.push(image_type);
				},
			}
		}
		assert!(failures.is_empty(), "failed: {failures:?}");
	}
}
