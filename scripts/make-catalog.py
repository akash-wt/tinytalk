#!/usr/bin/env python3
"""Regenerates src-tauri/packs.json: every language, its pack, and the pack's pinned size and SHA-256."""
import json, pathlib, urllib.request

REPO, REV = "TelegramMessenger/TinyASR", "0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239"
# pack -> [(engine code, English name, native name)]. Each language is listed under exactly one pack.
PACKS = {
 "en-ru-uk": [("en","English","English"),("ru","Russian","Русский"),("uk","Ukrainian","Українська")],
 "en-es-it-pt": [("es","Spanish","Español"),("it","Italian","Italiano"),("pt","Portuguese","Português")],
 "fr-de": [("fr","French","Français"),("de","German","Deutsch")],
 "hi-mr-ur": [("hi","Hindi","हिन्दी"),("mr","Marathi","मराठी"),("ur","Urdu","اردو")],
 "gu-bn-pa-si-or-as": [("gu","Gujarati","ગુજરાતી"),("pa","Punjabi","ਪੰਜਾਬੀ"),("si","Sinhala","සිංහල"),("or","Odia","ଓଡ଼ିଆ"),("as","Assamese","অসমীয়া")],
 "bn": [("bn","Bengali","বাংলা")],
 "ta-te-kn-ml": [("ta","Tamil","தமிழ்"),("te","Telugu","తెలుగు"),("kn","Kannada","ಕನ್ನಡ"),("ml","Malayalam","മലയാളം")],
 "zh": [("zh-Hans","Chinese (Simplified)","简体中文"),("zh-Hant","Chinese (Traditional)","繁體中文")],
 "yue": [("yue","Cantonese","粵語")],
 "ja": [("ja","Japanese","日本語")],
 "ko": [("ko","Korean","한국어")],
 "vi": [("vi","Vietnamese","Tiếng Việt")],
 "th-lo": [("th","Thai","ไทย"),("lo","Lao","ລາວ")],
 "id-ms": [("id","Indonesian","Bahasa Indonesia"),("ms","Malay","Bahasa Melayu")],
 "en-km": [("km","Khmer","ខ្មែរ")],
 "my": [("my","Burmese","မြန်မာ")],
 "ar": [("ar","Arabic","العربية")],
 "fa": [("fa","Persian","فارسی")],
 "he": [("he","Hebrew","עברית")],
 "ku": [("ku-Kurmanji","Kurdish (Kurmanji)","Kurmancî"),("ku-Sorani","Kurdish (Sorani)","سۆرانی")],
 "tr-az": [("tr","Turkish","Türkçe"),("az","Azerbaijani","Azərbaycanca")],
 "nl-sv-no-da-is-af": [("nl","Dutch","Nederlands"),("sv","Swedish","Svenska"),("no-Bokmål","Norwegian (Bokmål)","Norsk bokmål"),("no-Nynorsk","Norwegian (Nynorsk)","Norsk nynorsk"),("da","Danish","Dansk"),("is","Icelandic","Íslenska"),("af","Afrikaans","Afrikaans")],
 "hu-fi-et": [("hu","Hungarian","Magyar"),("fi","Finnish","Suomi"),("et","Estonian","Eesti")],
 "lt-lv": [("lt","Lithuanian","Lietuvių"),("lv","Latvian","Latviešu")],
 "pl-cs-sk": [("pl","Polish","Polski"),("cs","Czech","Čeština"),("sk","Slovak","Slovenčina")],
 "ro-sq": [("ro","Romanian","Română"),("sq","Albanian","Shqip")],
 "bg-sr-hr-bs-sl-mk": [("bg","Bulgarian","Български"),("sr","Serbian (Cyrillic)","Српски"),("sr_latn","Serbian (Latin)","Srpski"),("hr","Croatian","Hrvatski"),("bs","Bosnian","Bosanski"),("sl","Slovenian","Slovenščina"),("mk","Macedonian","Македонски")],
 "el": [("el","Greek","Ελληνικά")],
 "be": [("be","Belarusian","Беларуская")],
 "ka-hy": [("ka","Georgian","ქართული"),("hy","Armenian","Հայերեն")],
 "kk-ky": [("kk","Kazakh","Қазақша"),("ky","Kyrgyz","Кыргызча")],
 "uz": [("uz-Latn","Uzbek (Latin)","Oʻzbekcha"),("uz-Cyrl","Uzbek (Cyrillic)","Ўзбекча")],
 "tg": [("tg","Tajik","Тоҷикӣ")],
 "tk": [("tk","Turkmen","Türkmençe")],
 "tt-ba": [("tt","Tatar","Татарча"),("ba","Bashkir","Башҡортса")],
 "mn": [("mn","Mongolian","Монгол")],
 "am": [("am","Amharic","አማርኛ")],
}
url = f"https://huggingface.co/api/models/{REPO}/tree/{REV}/models"
files = {f["path"]: f for f in json.load(urllib.request.urlopen(url))}
packs = []
for pid, langs in PACKS.items():
    f = files[f"models/{pid}.tzf.gz"]
    packs.append({"id": pid, "size": f["size"], "sha256": f["lfs"]["oid"],
                  "languages": [{"code": c, "name": n, "native": v} for c, n, v in langs]})
out = {"base_url": f"https://huggingface.co/{REPO}/resolve/{REV}/models", "packs": packs}
p = pathlib.Path(__file__).resolve().parent.parent / "src-tauri" / "packs.json"
p.write_text(json.dumps(out, ensure_ascii=False, indent=1) + "\n")
print(len(packs), "packs,", sum(len(x["languages"]) for x in packs), "languages")
