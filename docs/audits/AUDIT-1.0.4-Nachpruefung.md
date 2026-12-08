# Nachprüfung zum Audit VisiCutR 1.0.4

Stand: 07.12.2026, Commit `2d724858` (`master`, 1.0.4 plus PR #30 mit den
Korrekturen H1 und M2–M6).

Grundlage ist `AUDIT-1.0.4.md` (Stand `fc35360a`). Geprüft wurde:

1. Die Korrekturen aus PR #30 (`fc35360a..2d724858`, rund 1000 Zeilen in
   `src/`): Stimmen sie, und lassen sie sich umgehen?
2. Was ist aus den übrigen Befunden geworden (M1, N1–N14, Reste aus 0.22.0)?
3. Build, Tests, Clippy, rustfmt und `cargo deny` am aktuellen Stand.

Für das Audit selbst wurde am Code nichts geändert; die Korrekturen stehen
unter „Stand der Behebung“. Proben liefen in einem eigenen Crate
außerhalb des Repositorys, im Release-Profil, unter Windows 11 mit
`1.90.0-x86_64-pc-windows-msvc`.

## Stand der Behebung

Behoben auf dem Branch `fix/audit-1.0.4-nachpruefung`. Danach: 462 Tests
bestanden, 3 ignoriert; Clippy, rustfmt und `cargo deny` sauber. Die Proben
unten wurden gegen den korrigierten Stand wiederholt.

| Befund | Änderung |
| --- | --- |
| M1 Zustimmung zum Abschneiden | `clip_to_bed` ist jetzt `Option<ClipConsent>`: Hash der Zeichnung und der Überstand je Seite, für den zugestimmt wurde. `Project::clips` und `part_clips` gelten nur, solange die Zeichnung dieselbe ist und keine Seite weiter übersteht (Toleranz 0,01 mm). `validate`, `cuts_off`, `ltt` (Schnitt, Gravur, Randhinweise) und der Vorschau-Fingerprint lesen nur noch darüber. Zurück aufs Bett schieben bleibt ohne neue Frage. Test: Verschieben nach außen, andere Seite, Vergrößern, andere Zeichnung, nicht aktives Teil. |
| M7 `data:`-Schreibweisen | `svg_image_size` zerlegt die URI mit `data-url`, dem Leser von usvg, und vergleicht den Typ wie `resolve_data`. Test mit sechs Schreibweisen. Probe: alle vier Umgehungen werden bei 10 Kopien abgelehnt. |
| M8 Marker | `check_expansion` zählt für `path`, `polyline`, `polygon` und `line` die Marker: `marker-start`, `-mid`, `-end` und `marker`, als Attribut oder im `style`, geerbt von den Eltern. Je Stützpunkt (höchstens Länge der Pfaddaten / 2) 256 Byte plus das Vierfache der expandierten Größe des Markers. Setzt ein `<style>` Marker, zählt jede Form mit dem größten Marker. Probe: 20 000 × 50 und 100 000 × 300 werden abgelehnt; 2 000 × 50 (0,4 s) und 10 000 Maßlinien mit Pfeilen bleiben erlaubt. |
| M9 Vorschau-Speicher | `svg::preview_side`: alle Vorschauen eines Projekts zusammen höchstens 64 Mio. Pixel (256 MB). Bis 25 verschiedene Zeichnungen 1600 px, darüber kleiner (1000 Teile: 253 px). `textures_for` zeichnet mit `render_within`. |
| N15 Neu laden | `refresh_part` beschneidet ohne frische Wahl nur Teile, die schon beschnitten sind (`has_canvas_clip`). Reicht die neu geladene Zeichnung sonst über die Seite, wächst die Zeichenfläche. Zeichnungen, die nur um die Linienbreite überstehen, bleiben wie sie sind. Test mit beiden Arten von Teilen. |
| N16a `preserveAspectRatio` | `user_units` folgt `none`, der Ausrichtung und `slice`, mit eigenem Maßstab je Achse. Test für fünf Werte, für `clip_to_canvas` und `fit_to_content`. |
| N1b, N2 Einfügen | `paste_part` behält `source_file` und `parametric.base_dir` nur, wenn ein Teil des Projekts denselben Wert schon hat (Kopie im selben Projekt). Sonst wird `source_file` entfernt und `base_dir` geleert; relative Bilder werden dann nicht eingebettet. |
| N17, N14 (Crates) | `clipboard-win` 5.5.0, `async-executor` 1.14.1, `pin-project-lite` 0.2.19, `tokio` 1.54.1. `cargo deny` meldet keine zurückgezogenen Crates mehr. |
| Cache-Kopie | `embed_external_images` prüft die Größe vor dem Kopieren aus dem Cache. |

Nicht behoben:

- N16b: CSS-Regeln mit Kindselektor greifen nach dem Beschneiden nicht
  mehr, weil der Inhalt in einem neuen `<g>` liegt.
- Rest zu M8: Marker, die ein Stylesheet setzt, werden nur grob gezählt
  (jede Form mit dem größten Marker). Rendern im UI-Thread ohne Frist
  bleibt.
- N1a, N2 beim Öffnen einer `.vcr`, N3–N13, die Größengrenze aus N14 und
  die Reste aus 0.22.0.
- Die Berichte zu 1.0.2 und 1.0.3 sind weiter nicht eingecheckt.

## Ergebnis in Kürze

| | |
| --- | --- |
| Tests | 457 bestanden, 0 fehlgeschlagen, 3 ignoriert (`cargo test --locked --all-targets`, Debug-Profil, MSVC). Java-Parität 170 s. |
| Clippy / rustfmt | sauber (`cargo clippy --locked --all-targets -- -D warnings`, `cargo fmt --check`). |
| `cargo deny check` | advisories, bans, licenses, sources ok. Warnungen: drei zurückgezogene Crates, siehe N17. |
| H1, M2, M4, M6 | behoben, Proben und Tests bestätigen es. |
| M3 | für `<use>` behoben; für eingebettete SVG-Bilder umgehbar (M7), Marker zählen nicht (M8). |
| M5 | nur für gleiche Teile behoben; verschiedene Teile brauchen weiter bis 10 GB (M9). |
| M1, N1–N14, Reste 0.22.0 | unverändert offen. |
| Neue Befunde | 3 mittel, 3 niedrig |
| Lasersicherheit | Kein neuer Weg gefunden, das Bett zu überschreiten. Die neuen Rahmen (`svg::visible_union`) können höchstens zu klein werden; `check_vector_paths` und der Gravurrand prüfen weiter unabhängig davon. |

---

## Mittel

### M7 – Aufwandsgrenze für eingebettete SVG-Bilder über die Schreibweise der `data:`-URI umgehbar (Probe)

**Ort:** `src/svg.rs:194–218` (`svg_image_size`), aufgerufen aus
`check_expansion` (`:92`).

**Fehler:** `svg_image_size` liest die `data:`-URI selbst und strenger als
usvg (Crate `data-url`), das danach `resolve_data` (`svg.rs:762`) aufruft.
Wo beide verschieden lesen, zählt das Bild mit 0 oder nur mit seiner
gepackten Größe, wird von usvg aber entpackt und je `<use>` neu geparst:

| Schreibweise | `svg_image_size` | usvg |
| --- | --- | --- |
| `data:IMAGE/SVG+XML;base64,…` | MIME unbekannt → 0 | schreibt den Typ klein → SVG |
| `data:image/svg+xml;BASE64,…` | kein `;base64` → Rohtext, kein gzip | Base64 |
| Base64 ohne `=` am Ende | Dekodierfehler → 0 | „forgiving base64“ nimmt es an |
| `data:image/svg+xml,%1F%8B…` | Rohtext, kein gzip | Prozent-Dekodierung → gzip |

**Probe:** ein SVGZ mit 19 MB entpackt (26 KB gepackt), in `<defs>`, 10-mal
benutzt:

- übliche Schreibweise: abgelehnt (`TooMuchWork`), wie im Test;
- alle vier Schreibweisen oben: `check_before_parsing` ist Ok;
- 500-mal benutzt (34 KB Datei, `IMAGE/SVG+XML`): `svg::render` braucht
  30,2 s. Das ist der Wert aus M3 (27,8 s).

Nach oben begrenzt nur das Markup des `<image>`-Elements, das je `<use>`
mitzählt: bei 26 KB sind etwa 2300 Kopien möglich, hochgerechnet 140 s im
UI-Thread. Der Speicher bleibt klein (61 MB).

**Behebung:** Die URI mit demselben Leser zerlegen wie usvg
(`data_url::DataUrl::process` und `decode_to_vec`, ist schon im
Abhängigkeitsbaum) und den Typ so vergleichen wie `resolve_data`. Im Zweifel
jedes `data:`-Bild, das nach dem Dekodieren mit `1f 8b` oder `<` beginnt,
als SVG zählen. Test mit den vier Schreibweisen.

### M8 – Marker vervielfachen ohne Grenze (Probe; im Audit 1.0.4 als „Rest zu M3“ genannt)

**Ort:** `src/svg.rs:92ff` (`check_expansion` zählt nur `<use>` und
Bilder), `svg.rs:884` (`render` im UI-Thread).

Ein Marker wird je Stützpunkt des Pfades gezeichnet. Ein einziger Pfad mit
`marker-mid` vervielfacht den Inhalt des Markers also so oft, wie er Punkte
hat, ganz ohne `<use>`.

**Probe:** ein Pfad, `marker-mid="url(#m)"`, der Marker aus kleinen
Dreiecken:

| Punkte × Formen | Datei | `render` | Speicher |
| --- | --- | --- | --- |
| 2 000 × 50 | 12 KB | 0,4 s | 56 MB |
| 20 000 × 50 | 102 KB | 3,3 s | 507 MB |
| 100 000 × 300 | 508 KB | nach 45 s abgebrochen | über 2 GB, steigend |

Der Aufwand wächst mit dem Produkt; die letzte Zeile wäre hochgerechnet
100 s und etwa 15 GB. Damit ist das Szenario von M3 (kleine Datei, App
hängt oder wird vom System beendet) über Marker weiter offen. Muster mit
`<use>` darin werden dagegen gezählt (Probe: 1000 × großer Pfad im
`<pattern>` wird abgelehnt).

**Behebung:** In `check_expansion` für jedes Element mit `marker-start`,
`marker-mid` oder `marker-end` (Attribut und `style`) die Zahl der
Pfadbefehle mal der expandierten Größe des Markers aufschlagen. Elemente
mit `marker`-Eigenschaft über CSS lassen sich so nicht erkennen; dafür
bleibt nur das Rendern im Hintergrund mit Frist, das schon bei M3 empfohlen
ist.

### M9 – `.vcr` mit vielen *verschiedenen* Teilen: weiter bis 10 GB Vorschau (Rechnung; „Rest zu M5“)

**Ort:** `src/main.rs:1614` (`textures_for`), `src/svg.rs:884–891`
(`render`: bis 1600 px auf der langen Seite), `src/project.rs:1221`.

Die Korrektur teilt Texturen nur zwischen Teilen mit gleicher SVG. Ein
Kommentar je Teil macht sie verschieden.

**Probe:** 999 Teile mit je `<svg … width="800" height="800"><!--i--></svg>`:
`validate_document` ist Ok, die Datei hat unter 1 MB, jede Vorschau hat
1600 × 1600 px = 10,24 MB, zusammen 10,2 GB beim Öffnen (dazu die Kopien
in der Grafikkarte). Nicht ausgeführt, nur gerechnet; ein einzelnes
`render` bestätigt die Größe.

Für den gutartigen Fall (verschachteltes Blatt mit Hunderten gleicher
Teile) ist M5 behoben. Gegen eine präparierte Datei hilft die Grenze von
1000 Teilen allein nicht.

**Behebung:** ein Gesamtbudget für Vorschau-Pixel (z. B. 256 MB): die
Auflösung je Teil aus der Teilgröße auf dem Bett und dem Restbudget
bestimmen, wie im Audit 1.0.4 schon vorgeschlagen.

---

## Niedrig

| # | Ort | Befund |
| --- | --- | --- |
| N15 | `main.rs:2286`, `main.rs:1939`, `compose.rs:1551` | „Neu laden“ und „Aktualisieren“ rufen `frame_drawing(…, whole = fit_policy == Some(true))`. `fit_policy` ist außerhalb des Importdialogs `None`. Ein Teil, das mit „Alles importieren“ geholt wurde, wird beim Neu laden deshalb ohne Rückfrage auf die Seite beschnitten: Die Objekte außerhalb fehlen danach im Auftrag. Im Audit 1.0.4 als Rest zu M2 genannt; seit M2 geht dabei aber Inhalt verloren, den der Benutzer ausdrücklich gewählt hat. Behebung: die Wahl am Teil speichern (`Part`), oder neu fragen, wenn die neu geladene Zeichnung über die Seite reicht. |
| N16 | `svg_import.rs:305–330` (`user_units`), `:183–229` (`clip_to_canvas`) | (a) Die Lage des Clips rechnet mit `preserveAspectRatio="xMidYMid meet"`. Bei `none`, `slice` oder anderer Ausrichtung sitzt das Clip-Rechteck falsch; Sichtbares kann abgeschnitten werden. Arbeitsfläche und Auftrag bleiben dabei gleich, weil beide den Clip beachten. (b) Der Inhalt kommt in ein neues `<g>`; CSS-Regeln mit Kindselektor (`svg > path`) greifen dann nicht mehr, Farben und damit die Zuordnung können sich ändern. Beides nicht mit Probe belegt. |
| N17 | `Cargo.lock` | `cargo deny` meldet jetzt drei zurückgezogene Crates: `clipboard-win` 5.4.1 (bekannt, N14), neu `async-executor` 1.14.0 und `pin-project-lite` 0.2.17. `cargo update -p …` für alle drei. `tokio` 1.53.2 steht weiter im Linux-Baum. |

Nebenbei:

- `AUDIT-1.0.4.md` sagt, die Berichte zu 1.0.2 und 1.0.3 lägen nicht im
  Repository. Sie liegen in diesem Arbeitsverzeichnis unversioniert unter
  `docs/audits/` (`AUDIT-1.0.2.md`, `AUDIT-1.0.2-Nachpruefung.md`,
  `AUDIT-1.0.3.md`) und sollten eingecheckt werden.
- `svg_import.rs:412–426`: Ein Bild aus dem Cache wird je Verweis ganz
  kopiert, bevor die Größe geprüft wird (bis 1000 × 13 MB kopieren).
  `uri.len() > room` vor dem `clone()` prüfen.

---

## Stand der Korrekturen aus PR #30

| Befund | Status | Nachweis |
| --- | --- | --- |
| H1 Stack | behoben | `tests/windows_stack.rs` besteht (PE-Kopf beider Programme ≥ 16 MB, auch im Debug-Profil). Probe: Mit 1 MB läuft eine Kette aus 300 und 500 `<use>` über (`0xC00000FD`), mit 2 MB laufen 300, 500 und 511 durch; ab 512 Gliedern lehnt usvg ab (Tiefe 1024). Nebenthreads mit Rusts 2 MB reichen also; Import und LaserScript laufen ohnehin mit 16 MB (`main.rs:1495`, `import/plf/script.rs:101`). |
| M2 Nur Zeichenfläche | behoben | Tests in `ltt`, `compose`, `svg_import` bestehen. Öffnen (`main.rs:1859`), Hinzufügen (`compose.rs:1448`), Neu laden und Aktualisieren (`compose.rs:1551`) benutzen `frame_drawing`. Objektnummern bleiben gleich; „Objekte auswählen“ (`selection::filter`) lässt die Clip-Gruppe stehen. Reste: bestehende Projekte (wie im Audit genannt), N15, N16. |
| M3 `<use>` | teilweise | `<use>`-Fächer, verschachtelte Ebenen, ungenutzte Definitionen in `<defs>` und `<use>` in Mustern werden abgelehnt (Probe). Offen: M7 (Bilder), M8 (Marker), Rendern im UI-Thread. |
| M4 Bild-Cache | behoben | Am Code nachgelesen, Test besteht: Schlüssel ist der kanonische Pfad, Größe wird vor dem Lesen gegen den Rest bis 20 MB geprüft, höchstens 1000 Verweise. |
| M5 Viele Teile | teilweise | Grenze 1000 in `validate_document` und `add_part`; alle Aufrufer geben den Fehler weiter (`compose.rs:685/721/1407/1647`, `main.rs:1685`). Rest siehe M9. |
| M6 Kameraserver | behoben | Am Code nachgelesen, Test besteht. Fremde Namen bekommen `403` ohne Aufnahme; mehrere `Host`-Zeilen müssen alle passen. Unverändert: Eine Seite kann mit `<img src="http://127.0.0.1:8088/…">` eine Aufnahme auslösen, das Bild aber nicht lesen. |

## Stand der übrigen Befunde aus dem Audit 1.0.4

Kein Commit seit `fc35360a` berührt diese Stellen; ein zweiter Prüfer hat
sie am aktuellen Stand nachgelesen.

| Befund | Status | Aktuelle Fundstelle |
| --- | --- | --- |
| M1 Zustimmung zum Abschneiden | offen | `project.rs:706–729` (`accept_clipping`); das Flag bleibt bei `compose::with_document` (`compose.rs:2192ff`: Anordnen, Duplizieren, Drehen, Anhängen), `remove_objects`, `set_text`, `set_parameters`, `reload_parts`, `update_part`, Verschieben und Skalieren. Zurückgesetzt wird es nur für das *neue* Teil in `Project::add_part` (`project.rs:998`). Der Kommentar in `main.rs:1772` sagt weiter das Gegenteil. |
| N1a, N1b | offen | `svg_import.rs:444–452`; `compose.rs:700–724` (`paste_part` ohne `replace_unsafe_image_folders`) |
| N2 | offen | `compose.rs:700–724`, `:1480–1492`; gilt auch für `source_file` aus einer geöffneten `.vcr` (`main.rs:1873–1881`) |
| N3 | offen | `svg_import.rs:589–620` (`is_network_path`) |
| N4 | offen | `main.rs:5789–5819` (`send_dialog`) |
| N5 | offen | `main.rs:2681–2728` (`export`) |
| N6 | offen | `bin/visicutr-cameraserver.rs:210–223`, `:266`, `:275` |
| N7 | offen | `import/pdf/ghostscript.rs:57–70` |
| N8 | offen | `camera.rs:1140–1208` |
| N9 | offen | `main.rs:2285`, `compose.rs:1541–1550`, `main.rs:1880`, `:5781` |
| N10 | offen | `compose.rs:911–929` |
| N11 | offen | `compose_ui.rs:66–75` |
| N12 | offen | `atomic.rs:10–15`; der Fehlerpfad (`:28–30`) löscht die Altdatei, ein zweiter Versuch gelingt |
| N13 | offen | `.github/workflows/rust-desktop.yml:167/177`. Lokal liefen die Tests jetzt im Debug-Profil (mit `overflow-checks`) durch. |
| N14 | offen | `Cargo.lock`; `devices_ui.rs:745`, `jobs_ui.rs:2138/2473`; siehe N17 |
| B3, B6, B7, CorelDRAW-Makro, N4-Rest (`jobs_ui.rs:231–249`), N6 alt | offen | wie im Audit 1.0.4 |
| B4 | nicht sicher feststellbar | `main.rs:3500–3528` |

---

## Empfohlene Reihenfolge

1. **M1:** Zustimmung zum Abschneiden an Zeichnung, Lage und Überstand
   binden. Der einzige offene Befund, bei dem Teile ohne neue Rückfrage aus
   dem Auftrag fallen; zusammen mit **N15**, das dieselbe Folge hat.
2. **M7:** `data:`-URIs mit `data-url` lesen. Klein, und schließt die Lücke
   in der gerade eingebauten Grenze.
3. **N1b/N2:** beim Einfügen `base_dir` und `source_file` verwerfen. Klein.
4. **M8/M9:** Marker in die Rechnung aufnehmen, Pixelbudget für die
   Vorschau; mittelfristig Rendern im Hintergrund mit Frist und Abbrechen
   (deckt auch N9 und den Rest von M3).
5. **N17/N14:** `cargo update` für die drei zurückgezogenen Crates und
   `tokio`.
6. Die übrigen niedrigen Punkte; die Berichte 1.0.2 und 1.0.3 einchecken.
