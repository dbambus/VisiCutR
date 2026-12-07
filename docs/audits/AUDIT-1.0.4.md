# Audit VisiCutR 1.0.4

Stand: 07.12.2026, Commit `fc35360a` (1.0.4 plus serde_json-Update).

Grundlage ist das Folge-Audit 0.22.0. Es liegt nur auf dem Branch
`backup/master-0e02f75a` und dort unter `visicut-rust/AUDIT-0.22.0.md`.
Die Berichte zu den Audits von 1.0.2 und 1.0.3 liegen nicht im Repository;
deren Fixes sind über die Commit-Titel und den CHANGELOG nachvollzogen.

Geprüft wurde dreierlei:

1. Was ist aus den Befunden von 0.22.0 und den damals offenen Punkten
   geworden?
2. Der Code seit 1.0.3 (`cc7c7312..HEAD`):
   - Motiv größer als der Bauraum,
   - Kamera v3,
   - Skalieren,
   - die Korrekturen N17–N30,
   - CI.
3. Ein neuer Durchgang durch alle Stellen, an denen fremde Daten
   hereinkommen. Anlass ist die Neuaufteilung des Import-Codes vom 06.11.

Am Code wurde nichts geändert. Proben liefen in eigenen Crates außerhalb
des Repositorys.

## Stand der Behebung

| Befund | Änderung |
| --- | --- |
| H1 Stack | `build.rs` setzt für die Programme unter Windows 16 MB Stack, mit MSVC über `/STACK`, mit GNU über `--stack`. Der Test `tests/windows_stack.rs` prüft den PE-Kopf beider Programme und rendert eine Kette aus 2000 `<use>` in einem Thread mit 16 MB. |
| M2 Objekte außerhalb der Seite | `svg_import::clip_to_canvas` legt bei „Nur Zeichenfläche“ einen `clipPath` um die Zeichnung, der um die halbe breiteste Linie plus 0,5 px über die Seite reicht. Ein Objekt bündig am Rand bleibt damit ganz. `frame_drawing` wird beim Öffnen, Hinzufügen und Neu laden benutzt. Schnitt (`geometry`) und Gravur (resvg) beachten den Clip schon. Die Rahmen beachten ihn jetzt auch (`svg::visible_union`, je Objekt geschnitten): Gravurfläche und Kopfzeile in `ltt`, Drehen, Anordnen, Verschachteln und Hülle in `compose`. Damit ist auch A7 behoben. Verschachteln steigt in die Clip-Gruppe hinab. Tests: Auftrag gleich wie ohne das verborgene Objekt (Schnitt und Gravur), Rahmen beim Drehen, Teile beim Verschachteln. |

| M3 `<use>`-Vervielfachung | `svg::check_nesting` (damit vor jedem Parsen, auch beim Öffnen von Projekten und in `sub_svg`) prüft jetzt auch die Expansion: Jedes Element zählt mit seinem Markup, jedes `<use>` mit 1 KB plus der Expansion des Ziels, eingebettete SVG-Bilder mit ihrer entpackten Größe. Über 64 MB wird die Zeichnung abgelehnt (`SvgError::TooMuchWork`). Die Rechnung läuft ohne Rekursion und mit einem Wert je Element. Zyklen zählen nichts. Definitionen in `<defs>` und `<symbol>` zählen erst dort, wo sie benutzt werden. Test mit allen drei Proben: 1000 × großer Pfad, 10⁵ Instanzen und ein SVGZ, das 10-mal benutzt wird. 5000 Glyphen-`<use>` bleiben erlaubt. |
| M4 Bild-Cache | Der Cache in `embed_external_images` ist nach dem kanonischen Pfad geschlüsselt. Vor dem Lesen wird die Größe des `data:`-URI aus der Dateigröße gegen den freien Platz bis 20 MB geprüft. Was nicht passt, wird nicht gelesen. Gelesen wird höchstens 10 MB + 1 Byte, auch wenn die Datei inzwischen gewachsen ist. Höchstens 1000 Dateiverweise je Dokument werden nachgeschlagen. Test: 200 Schreibweisen eines 6-MB-PNG ergeben 2 Einbettungen und 198 Hinweise; 5000 fehlende Bilder ergeben 1001 Hinweise. |
| M5 Viele Teile | `project::MAX_PARTS` = 1000. `validate_document` lehnt Dateien mit mehr Teilen ab. `Project::add_part` gibt einen Fehler zurück, wenn das Projekt voll ist; das deckt Hinzufügen, Einfügen, Duplizieren, Text, Reststück und Zusatzteile ab. Die Vorschau teilt eine Textur für alle Teile mit gleicher SVG, auch für die gerade erzeugten (`textures_for`). |
| M6 Kameraserver | Ohne Anmeldung beantwortet der Server nur Anfragen mit `Host` gleich einer IP-Adresse (IPv4, `[IPv6]`), `localhost` oder einem mit `--allow-host NAME` genannten Namen. Alles andere bekommt `403`, ohne Aufnahme. Mit Anmeldung ist jeder Host erlaubt. Anfragen ohne `Host` (HTTP/1.0) kommen nicht vom Browser und werden beantwortet. |

Rest zu M3: Verweise über `url(#…)` (Muster, Marker, Masken, Clips) und
Rastergrafiken, die vielfach benutzt werden, zählen nicht in die Expansion.
Rendern und `fit_to_content` laufen weiter im UI-Thread; eine Zeichnung
knapp unter der Grenze kann ihn einige Sekunden aufhalten.

Rest zu M5: Die Vorschau rendert weiter jede verschiedene SVG mit bis zu
1600 × 1600 px. 1000 verschiedene Teile brauchen damit bis zu 10 GB. Die
Auflösung an die Teilgröße zu koppeln steht noch aus.

Rest zu M6: Wer den Server ohne Anmeldung mit `--bind 0.0.0.0` betreibt
und in VisiCutR einen Rechnernamen als Kamera-URL eingetragen hat, muss
diesen Namen jetzt mit `--allow-host` nennen.

Rest zu M2: Bestehende Projekte, deren Teile noch ohne Clip importiert
wurden, lasern Verborgenes weiterhin, bis die Teile neu geladen werden. Ein
Teil, das mit „Alles importieren“ geholt wurde, wird beim „Neu laden“ ohne
erneute Frage auf die Seite beschnitten. So war es schon vorher, nur dass
das Verborgene bisher trotzdem gelasert wurde.

## Ergebnis in Kürze

| | |
| --- | --- |
| Tests | 448 bestanden, 0 fehlgeschlagen, 3 ignoriert (`cargo +1.90.0-x86_64-pc-windows-gnu test --locked --all-targets`). Der Java-Paritätstest braucht jetzt 411 s. |
| Clippy / rustfmt | sauber. Ausnahme ist der bekannte Fehlalarm `missing_const_for_thread_local` in `import/mod.rs:84/102`, der nur mit der GNU-Toolchain kommt. |
| Abhängigkeiten | `cargo deny` läuft in der CI, auch wöchentlich. Lokal nicht gelaufen. Weiter in `Cargo.lock`: `clipboard-win` 5.4.1 (yanked, über arboard/egui-winit gelinkt) und `tokio` 1.53.2 (unsound, nur im Linux-Baum). |
| Befunde 0.22.0 | großteils neu behoben (Audits 1.0.2/1.0.3). Der Stack-Fix fehlt, siehe H1. |
| Neue Befunde | 1 hoch, 6 mittel, 14 niedrig |
| Lasersicherheit | Kein Weg gefunden, das Bett zu überschreiten oder Leistung, Tempo und Durchgänge unbemerkt zu ändern. Das Abschneiden am Bett wirkt in Schnitt, Gravur und 3D-Gravur (Probe). |

### Verlorene Commits

Die vier Fix-Commits aus dem Folge-Audit 0.22.0 sind nicht in `master`
angekommen:

- `15d5a0ba`
- `a7ea3b7f`
- `e41b71e6`
- `91596053`

Sie liegen nur auf `backup/master-0e02f75a`. A1, B1, die Entitäten-Prüfung
und die TLS-Kette wurden später auf anderem Weg neu gelöst. **Nicht**
nachgebaut wurden:

- der 16-MB-Stack (H1),
- „jedes Bild aus einem fremden Ordner melden“ (siehe N1),
- die Updates für `tokio` und `clipboard-win`.

---

## Hoch

### H1 – Absturz unter Windows durch `<use>`-Ketten (Fix aus 0.22.0 verloren)

**Ort:**

- `build.rs`: setzt keinen Stack.
- `src/svg.rs:677`: `render` läuft im UI-Thread. Aufgerufen wird es von
  `src/main.rs:1755` (Import) und von `:1865` bzw. `:1614–1650` (Öffnen
  einer `.vcr`, `textures_for`).

**Fehler:** Eine flache `<use>`-Kette besteht `check_nesting`. usvg geht
sie aber rekursiv durch.

Probe (zwei Prüfer unabhängig):

- Mit 1 MB Stack, wie in der MSVC-Exe aus der CI, laufen 300 bis 510
  Glieder über: „thread has overflowed its stack“, der Prozess bricht ab.
- Mit 2 MB (GNU-Build) läuft es durch.
- Ab etwa 800–900 Gliedern greift das Knotenlimit von usvg.

**Szenario:** Eine präparierte SVG, `.vcr` oder PLF (≈15 KB) öffnen, oder
ein entsprechendes Teil einfügen. Die App stürzt ab, ungesicherte Arbeit ist
verloren.

**Behebung:**

- `e41b71e6` übernehmen: In `build.rs` `/STACK:16777216` (MSVC) bzw.
  `-Wl,--stack,16777216` (GNU) setzen.
- Zusätzlich einen Test, der in einem Thread mit 1 MB eine Kette mit
  500 Gliedern rendert, oder der den PE-Kopf prüft.

---

## Mittel

### M1 – Zustimmung zum Abschneiden gilt weiter, auch wenn sich das Teil ändert (Probe)

**Ort:**

- `src/project.rs:703–723` (`accept_clipping`), `Part::clip_to_bed`
  (`:244`) und `set_active` (`:931`).
- Das Flag wird übernommen von `compose::array`, `duplicate`
  (`compose.rs:1022–1076`), `transform` (`:849`), `set_text` (`:321–348`),
  `reload_parts`, `update_part`, `set_parameters`, `remove_objects` und
  `append_files`.
- Der Kommentar in `main.rs:1761–1763` sagt das Gegenteil.

**Probe:**

- Ein Teil ragt 50 mm über das Bett, der Benutzer stimmt dem Abschneiden
  zu.
- Danach „Anordnen 8×1“: Das Teil ist 1235 mm breit, `clip_to_bed` bleibt
  gesetzt, `validate()` ist Ok.
- `prepare` verwirft die Kopien 2–8 ohne neue Rückfrage.
- Genauso bei Drehen um 90° (das Teil ragt dann auch oben hinaus) und beim
  Verschieben oder Vergrößern.

**Folge:** Es fehlen Teile im Auftrag, ohne dass der Benutzer neu gefragt
wurde. Das Bett wird nicht überschritten.

**Behebung:** Die Zustimmung an einen Hash von Zeichnung und Lage und an
den zugestimmten Überstand binden. Ändert sich die Zeichnung oder wächst
der Überstand, neu fragen.

### M2 – Objekte außerhalb der Zeichenfläche werden gelasert, aber auf der Arbeitsfläche nicht gezeigt (Probe)

**Ort:**

- `main.rs:1845`: „Nur Zeichenfläche“ lässt die SVG unverändert.
- `svg.rs:677–689`: Die Arbeitsfläche zeigt nur die Seite.
- `svg_edit.rs:83` setzt `overflow="visible"`.

**Probe:** Eine 100-mm-Seite mit einem Schneide-Rechteck bei x = 150 mm:

- Der Auftrag wächst von 203 auf 257 Bytes, die Laufzeit von 14,6 auf
  16,2 s.
- Nach einer Drehung um 30° wird der Rahmen 171 statt 111 mm breit. Das
  ist die eigentliche Ursache des alten A7.

**Nicht geprüft:** ob der Reiter „Vorschau“ das Objekt zeigt.

**Behebung:** Bei „Nur Zeichenfläche“ auf die Seite clippen, wie es die
Arbeitsfläche zeigt. Alternativ Objekte außerhalb der Seite melden.

### M3 – `<use>`-Vervielfachung ohne Aufwandsgrenze, im UI-Thread (Probe)

**Ort:**

- `svg.rs:645–650` (`check_before_parsing`) und `svg.rs:677`.
- `svg_import.rs:117–120` (`fit_to_content`, aufgerufen in `main.rs:1842`
  und `:2016`).
- `compose.rs:1600`, `:1637`.
- `sub_svg` in `svg.rs:584–613`.

usvg begrenzt nur auf 10⁶ Knoten. Ein großer Pfad oder ein eingebettetes
SVGZ (bis 20 MB) wird je `<use>` neu verarbeitet, ohne Cache und ohne
Gesamtbudget.

**Probe (Release):**

- 137 KB mit 1000 × 20 000 Segmenten: `render` braucht 83 s.
- 15 KB mit 10⁵ Instanzen: Allein das Parsen braucht 19 s und 2–2,8 GB.
- 37 KB mit einem 19-MB-SVGZ und 500 `<use>`: 27,8 s.
- Bei fünf Ebenen wird der Speicher knapp; das ist hochgerechnet.

PDF ist über hayro-svg ebenso betroffen, weil Glyphen als `<use>` kommen.

**Behebung:**

- vor dem Parsen ein Budget für die expandierte Arbeit (Instanzen ×
  Teilbaum bzw. Segmente),
- einen Cache für `sub_svg`,
- Rendern und `fit_to_content` im Hintergrund mit Frist und Abbrechen.

### M4 – Speicherbombe über den Bild-Cache beim SVG-Import (Probe)

**Ort:** `svg_import.rs:264–267` und `:282–289`.

- Der Cache ist nach dem *nicht kanonischen* Pfad geschlüsselt.
- `data_uri` liest die Datei und kodiert sie in Base64, bevor die
  20-MB-Grenze greift.
- Auch Abgelehntes bleibt im Cache.

**Probe:** Eine 59-KB-SVG mit 1000 Schreibweisen desselben 10-MB-PNG
(`../1/../0/a.png`, Groß- und Kleinschreibung) braucht in 15 s 12,8 GB.

**Szenario:** Ein ZIP oder eine PLF mit SVG und PNG. Ein Speicherüberlauf
beendet den ganzen Prozess.

**Behebung:**

- nach `canonicalize` cachen,
- die Dateigröße vor dem Lesen gegen das Restbudget prüfen,
- nur eingebettete Bilder behalten,
- die Zahl der Bildverweise begrenzen.

### M5 – `.vcr` mit sehr vielen Teilen: Vorschau-Speicher ohne Grenze (Probe)

**Ort:**

- `project.rs:1076ff` (`validate_document`): keine Obergrenze für Teile.
- `main.rs:1614–1650` (`textures_for`): bis zu 1600×1600 px je Teil, ohne
  gleiche Teile zusammenzufassen.

**Probe:** Eine 139-KB-`.vcr` mit 301 gleichen Teilen braucht in 2,3 s
2,9 GB. 25 MB erlauben etwa 55 000 Teile; das reicht sicher für einen
Absturz beim Öffnen.

**Behebung:**

- die Zahl der Teile begrenzen, z. B. auf 1000,
- Texturen für gleiche SVG wiederverwenden,
- die Auflösung an die Teilgröße koppeln.

### M6 – Kameraserver auf 127.0.0.1: Eine Website kann das Kamerabild lesen (DNS-Rebinding, Probe)

**Ort:** `src/bin/visicutr-cameraserver.rs`:

- `:137–144`: Standard ist 127.0.0.1 ohne Anmeldung.
- `:318–343`: Der `Host`-Header wird nicht geprüft.

**Probe:** `curl -H "Host: evil.attacker.example" …/visicam.jpg` ergibt
`200`.

**Szenario:** Der Server läuft lokal, etwa mit der Laptopkamera. Eine
besuchte Website bindet ihre Domain per Rebinding an 127.0.0.1 und liest
das Foto. Schon ein `<img src>` löst die Aufnahme aus.

**Behebung:** Nur `Host` = `127.0.0.1`, `localhost` oder die Bind-Adresse
annehmen. Alternativ auch lokal ein Token verlangen.

---

## Niedrig

| # | Ort | Befund |
| --- | --- | --- |
| N1 | `project.rs:1176–1196`, `compose.rs:700–724` | Bildordner parametrischer Teile: Beim Öffnen einer `.vcr` wird er auf den Ordner der `.vcr` gesetzt, Netzwerkpfade sind gesperrt. Aber: (a) Bilder aus dem Ordner der `.vcr` (etwa Downloads) werden ohne Hinweis eingebettet; der verlorene Fix `15d5a0ba` meldete jedes Bild. (b) **Einfügen aus der Zwischenablage** übernimmt `base_dir` ungeprüft (Probe: beliebiger lokaler Ordner, `warnings=[]`). |
| N2 | `compose.rs:1477–1501`, `:708–724` | `source_file` aus einer fremden `.vcr` oder der Zwischenablage: ⌘R liest beliebige lokale Dateien (alt N12/B1). UNC ist gesperrt. Behebung: beim Einfügen `source_file = None`. |
| N3 | `svg_import.rs:455–466` | Pfade mit führendem `/` hängen unter Windows am Laufwerk des Arbeitsverzeichnisses. Startet VisiCutR von einer Freigabe, erreicht `/x/y.svg` bei „Neu laden“ SMB. Behebung: vor der Prüfung mit `std::path::absolute` auflösen. |
| N4 | `main.rs:5793` | Das „Sicherheitsnetz“ vor dem Senden vergleicht die *Vorschau* mit dem Projekt, gesendet wird aber `pending.send`. Ändert sich das Projekt bei offenem Sendedialog, geht der alte Auftrag hinaus. Ein konkreter Auslöser ist nicht bekannt. Behebung: Fingerprint in `pending.send` speichern. |
| N5 | `main.rs:2666ff` | Der Export fragt bei beschnittener Gravur nicht nach (`engrave_trim` gibt es nur beim Senden). |
| N6 | `bin/visicutr-cameraserver.rs:204–210`, `:266` | `kill(-pid)` nach `try_wait`: Die Prozessgruppe kann schon leer sein und ihre Nummer neu vergeben, dann trifft das Signal eine fremde Gruppe. Bei einem Fehler in `try_wait` (`:250/255`) fehlt außerdem `stop()`. |
| N7 | `import/pdf/ghostscript.rs:45–70`, `main.rs:6413–6425` | Ghostscript läuft weiter, wenn die App während des Lesens beendet wird (`{} loop` mit 100 % CPU). Es gibt kein Job Object und keinen Wächter; das gilt nur, wenn Ghostscript für PostScript freigegeben ist. Bei einem `try_wait`-Fehler (`:66`) fehlt das Beenden. |
| N8 | `camera.rs:1140ff`, `devices_ui.rs:1857` | `marker_mapping` probiert alle Zuordnungen durch, etwa 11⁶ bei 6 Marken, und das im UI-Thread. |
| N9 | `compose.rs:1543–1551`, `main.rs:1865` | Rest von A6: „Neu laden“ rendert parametrische Teile im UI-Thread ohne `DEADLINE` (bis 5 s je Teil). Die `.vcr` wird im UI-Thread gerendert. „Abbrechen“ lässt den Lesethread weiterlaufen. |
| N10 | `compose.rs:909–928` | Rest von A8: Text, der verzerrt und schräg gedreht ist, verliert beim Bearbeiten die Verzerrung (2×1 bei 30°: 39,0×26,7 → 29,0×23,0 mm). Das ist bewusst so, aber ohne Hinweis. |
| N11 | `compose_ui.rs:66–75` | „Text bearbeiten“: Ist das Teil gelöscht und gibt es genau eine gleiche Kopie, geht der Text in die Kopie statt der Meldung `TextPartGone`. |
| N12 | `atomic.rs:10–15` | `<datei>.<pid>.tmp` mit `create_new`: Liegt nach einem Absturz eine solche Datei herum und kommt dieselbe PID wieder, scheitert das Sichern mit `AlreadyExists`. |
| N13 | `.github/workflows/rust-desktop.yml:159–177` | Die CI testet nur im Release-Profil, also ohne `overflow-checks` und `debug-assertions`. |
| N14 | `Cargo.lock`, `devices_ui.rs:745`, `jobs_ui.rs:2138/2473` | `clipboard-win` 5.4.1 (yanked) und `tokio` 1.53.2 aktualisieren. Vom Benutzer gewählte Einstellungsdateien werden ohne Größengrenze gelesen. |

Weiter offen aus 0.22.0, unverändert und klein:

- B3: ⌘F ohne Prüfung der Koordinaten.
- B4: ⌘C bei markiertem Labeltext.
- B6: Schriftliste synchron beim ersten Öffnen.
- B7: Illustrator ohne `artBoardClipping`.
- CorelDRAW-Makro: `VISICUTR_CONFIG_DIR` fehlt, `TemporaryFolder()` steht
  vor `On Error`.
- N4-Rest: `assign` kann einen 65. Schritt anlegen.
- N6: Das ganze Motiv nimmt nur den ersten Satz; jetzt mit Hinweis.
- Authenticode-Signatur für Windows fehlt.

---

## Stand der Befunde aus dem Folge-Audit 0.22.0

| Befund | Status | Commit / Bemerkung |
| --- | --- | --- |
| A1 `base_dir` aus `.vcr` | teilweise | `0fe0ba4c`, `ec82056d`; Rest siehe N1 |
| A2 Entitäten | behoben | `0fe0ba4c`, `41dff2ba`, `ec82056d`; strenger als im Backup |
| A2 `<use>`/Stack | **offen** | siehe H1 |
| A3 DXF je Instanz | behoben | `0fe0ba4c` (10⁷ Besuche, Frist) |
| A4 Hilfsprozess | behoben | `0fe0ba4c` (zählender Allokator 2 GB auf allen Systemen, Wächter-Thread) |
| A5 `data:`-SVGZ | behoben | `0fe0ba4c` (`take(20 MB)`); Vervielfachung siehe M3 |
| A6 Fristen/Abbrechen | teilweise | `0fe0ba4c`; Rest siehe N9 |
| A7 Drehen | offen | Ursache siehe M2 |
| A8 Text-Maßstab | teilweise | `08adddb7`; Rest siehe N10 |
| A9 Text-Fenster | behoben | `0fe0ba4c`, `21339226`; Rest siehe N11 |
| A10 rc-Hinweis | entfällt | 1.0.x |
| B1/N12 `source_file` | teilweise | Netzwerkpfade gesperrt; Rest siehe N2 |
| B2 ⌘V bei Dialog | behoben | `0fe0ba4c` |
| B5 Zuordnungen fsync | behoben | `0fe0ba4c` |
| B8 Kamera-URL UNC | behoben | `0fe0ba4c` (nur http/https) |
| B9 Kameraserver | teilweise | `dd9485f0`; siehe N6 |
| B10 `devices.json` 0644 | behoben | `0fe0ba4c` |
| M11, Mehrfach-Drop, Export synchron, N2, N3, N7, N9, N11, N13–N15, Inkscape-IDs | behoben | `0fe0ba4c` u. a. |
| TLS-Kette, `cargo deny` in CI, Toolchain-Komponenten, `.travis.yml` | behoben | `7e0eee4b` u. a. |

---

## Geprüft und in Ordnung

- **Abschneiden und Skalieren auf das Bett:**
  - Vektoren werden geschnitten (Liang–Barsky gegen das feste Bett
    1000×600), LaserScript mit korrekter Leerfahrt. Danach folgt weiter
    `check_vector_paths`.
  - Gravur und 3D-Gravur bleiben mit Versatzrand im Bett (Probe für alle
    Ränder und Ecken).
  - Rundachse doppelt geprüft.
  - `scale_to_bed` ist widerrufbar und sicher gegen NaN.
  - Der Vorschau-Fingerprint enthält `clip_to_bed`.
- **Netzwerkpfade:** `\\h\s`, `//h/s`, `/\h`, `\??\UNC`, `\\?\UNC`,
  `\\.\`, `GLOBALROOT`, `file://host`, `%5C%5C` und `absref` werden alle
  abgewiesen. Ausnahme sind bereits verbundene, gemappte Laufwerke.
- **Hilfsprozess:**
  - Eine Speicherbombe wird nach 0,4 s gestoppt, Endlosarbeit nach 6,1 s
    (Probe unter Windows). Danach bleiben keine Prozesse zurück.
  - Kein Deadlock bei den Pipes.
- **Archive:** Grenzen für PLF, FabLab, Geräte und Zuordnungen. 300 000
  Zip-Einträge werden nach 1,7 s abgelehnt (Probe).
- **Netzwerk:** rustls 0.23.46 und webpki 0.103.17, Zugangsdaten werden bei
  Weiterleitungen nicht mitgeschickt. Größen- und Zeitgrenzen für Update,
  Lab und Kamera; `html_url` nur unter `/releases/`.
- **Einzelinstanz:** nur 127.0.0.1, 128-Bit-Token, Fristen.
  `--execute` öffnet nur die Bestätigung.
- **CI:** Actions per SHA gepinnt, minimale Rechte, der Cache wird nur von
  `master` gespeichert. Secrets werden nicht in PRs genutzt. Veröffentlicht
  wird nur aus `dbambus/VisiCutR`.

## Empfohlene Reihenfolge

1. **H1:** `e41b71e6` (Stack) übernehmen, mit Test.
2. **M1** (Zustimmung binden) und **M2** (auf die Seite clippen oder
   melden). Beide betreffen, was gelasert wird.
3. **N1b/N2:** Beim Einfügen `base_dir` und `source_file` verwerfen. Das
   ist klein.
4. **M6:** `Host`-Prüfung im Kameraserver. Das ist klein.
5. **M3–M5:** Aufwand- und Speicherbudgets (`<use>`, Bild-Cache,
   Teilezahl).
6. Danach die übrigen niedrigen Punkte. Außerdem den Branch
   `backup/master-0e02f75a` nach der Übernahme löschen oder bewusst
   behalten.
