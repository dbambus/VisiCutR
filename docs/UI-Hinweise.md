# UI-Hinweise und Rückfragen

Richtlinie für Meldungen, Hinweise und Rückfragen in der egui-Oberfläche
(`src/main.rs`, `src/devices_ui.rs`). Ziel: Jeder Dialog sieht gleich aus,
und nie liegen zwei Dialoge übereinander. Alle Dialoge nutzen dafür die
Bausteine in `src/form.rs`; einen Dialog von Hand mit `egui::Modal` und
eigenen Rahmen zu bauen, ist nicht vorgesehen.

## Welche Form wofür

| Form | Wann | Beispiel |
|---|---|---|
| **Statuszeile** (`messages.status`) | Rückmeldung nach einer Aktion, nichts zu entscheiden | „Auf den Bauraum skaliert (75,0 %)“ |
| **Banner über dem Arbeitsbett** | Zustand des Projekts, solange er besteht | Motiv außerhalb des Betts, Motiv größer als der Bauraum |
| **Hinweis** (`messages.alert`, `alert_dialog`) | Etwas ist passiert, der Anwender soll es lesen; nur „OK“ | „PDF enthält 2 Seiten; nur Seite 1 wurde importiert“ |
| **Rückfrage** (`pending.*`, eigener `…_dialog`) | Der Anwender muss wählen, bevor es weitergeht | Senden, Bauraum überschritten, Dateien ersetzen |

Was sich mit einer Statuszeile sagen lässt, wird kein Dialog.

## Aufbau eines Dialogs

```rust
let modal = form::dialog(ctx, egui::Id::new("name"), form::ACCENT, |ui| {
    form::dialog_title(ui, tr("Vorhandene LTT-Dateien ersetzen?"), true, form::ACCENT);
    form::dialog_text(ui, tr("…"));
    form::dialog_buttons(ui, |ui| {
        cancel = ui.add(form::secondary_button(tr("Abbrechen"))).clicked();
        replace = ui.add(form::primary_button(tr("Ersetzen"))).clicked();
    });
});
```

| Baustein | Was er festlegt |
|---|---|
| `form::dialog` | Popup-Rahmen außen, innen Rahmen in der Farbe, Radius 7, Rand 18 × 14, Breite `DIALOG_WIDTH` (460); mit der Maus verschiebbar (Fläche und Text, nicht die Knöpfe), bleibt im Fenster, öffnet wieder mittig |
| `form::dialog_title` | Titel zentriert in `form::bold(20.0)`; mit `true` davor „⚠“ in der Farbe |
| `form::dialog_text` | Text zentriert |
| `form::dialog_recommendation` | „Empfohlen: …“ zentriert in Fettschrift; nur wenn eine Wahl klar die bessere ist, und dann die Hauptaktion |
| `form::dialog_buttons` | Knopfzeile mittig, Abstand darüber |
| `form::secondary_button` | Knopf in der Höhe des Hauptknopfs (28 pt) |
| `form::primary_button` | Hauptaktion, orange |

Regeln:

- **Farbe:** `form::ALERT_RED` für Hinweise, `form::ACCENT` für Rückfragen,
  Senden und Fortschritt. Keine neuen `Color32::from_rgb(…)` in Dialogen.
- **⚠ im Titel:** bei Hinweisen und bei Rückfragen, bei denen etwas
  verloren geht, überschrieben oder abgeschnitten wird. Nicht bei
  Angeboten (FabLab-Einstellungen), Fortschritt (Lesen) und Senden (✈).
- **Knöpfe:** von links nach rechts Abbrechen/Ablehnen/Später, weitere
  Wahl, **Hauptaktion ganz rechts**. Ist das Abbrechen selbst die
  Empfehlung (`dialog_recommendation`), ist „Abbrechen“ der Hauptknopf
  rechts und die andere Wahl heißt „Trotzdem …“. Genau ein `primary_button`; ein
  Hinweis hat nur „OK“. Knöpfe sagen, was passiert („Auf Bauraum
  skalieren“), nicht „Ja“/„Nein“.
- **Text:** kurze Sätze, Maße mit Einheit („800 × 800 mm“). Listen
  (Dateinamen) zentriert, lange Listen in eine `ScrollArea` mit fester
  Höhe.
- **Schließen:** Escape und Klick neben den Dialog
  (`modal.should_close()`) wirken wie Abbrechen.

## Nie zwei Dialoge übereinander

- Es ist immer höchstens **ein** Dialog sichtbar. `dialogs()` in
  `src/main.rs` zeichnet zuerst einen offenen Hinweis, sonst die erste
  offene Rückfrage in fester Reihenfolge, sonst den Lesedialog; die
  anderen bleiben in `pending` liegen, bis sie dran sind.
- Eine neue Rückfrage bekommt ein Feld in `Pending`, einen Eintrag in
  `Pending::asking()` und einen Zweig in `dialogs()`. Dialoge außerhalb
  von `dialogs()` (FabLab-Angebot) warten, solange
  `messages.alert` oder `pending.asking()` gesetzt ist.
- Eine Rückfrage, die einen Befehl unterbricht (Senden, Export,
  Vorschau), merkt sich den Befehl und führt ihn nach der Antwort mit
  `self.run(ctx, command)` weiter aus.

## Banner über dem Arbeitsbett

- Volle Breite, `inner_margin(Margin::symmetric(20, 8))`, weiße Schrift,
  Text beginnt mit „⚠ “.
- Rot (`200, 40, 40`): Der Auftrag lässt sich so nicht senden.
- Orange (`BANNER_WARNING`): Senden geht, aber mit Rückfrage oder
  Einschränkung.
- Höchstens ein Banner; der rote hat Vorrang. Mehrere Hinweise derselben
  Farbe stehen als Zeilen im selben Banner.
- Auf der Arbeitsfläche passt die Schraffur zur Farbe: rot, was über das
  Bett hinausragt und abgeschnitten wird; orange, was auf dem Bett liegt,
  aber nicht gelasert wird (Rand einer Gravur für den Zeilenversatz).
  Schmale Flächen werden mindestens 6 Punkte breit gezeichnet.

## Texte

- Deutsch ist der Schlüssel: `tr("…")`, mit Platzhaltern
  `tr!("… {name}", name = …)`.
- Jeder neue Text braucht Übersetzungen in allen Tabellen unter
  `resources/i18n/`. Der Test `i18n::tests` schlägt sonst fehl;
  `cargo test --lib i18n::tests::export_missing -- --ignored` listet die
  fehlenden (siehe [Entwicklung](Entwicklung.md#übersetzungen)).
- Knöpfe sagen, was passiert („Auf Bauraum skalieren“), nicht „Ja“/„Nein“.

## Prüfen

Ein neuer oder geänderter Dialog wird vor dem Commit im echten Programm
angesehen, nicht nur übersetzt und getestet. Bildschirmaufnahme:

```sh
cargo run --release --features screenshot --bin visicutr -- DATEI --capture bild.png
```

Das Bild entsteht nach zehn ruhigen Bildern. Wer den Dialog dafür
vorübergehend per Code öffnet, öffnet ihn früh genug: Ein Modal blendet
ein, ein zu früh aufgenommener Dialog wirkt blass. Den Hilfscode danach
wieder entfernen.

Checkliste:

- [ ] Mit `form::dialog` und den übrigen Bausteinen gebaut
- [ ] Farbe und ⚠ passend zur Art
- [ ] Knöpfe mittig, Hauptaktion rechts, alle gleich hoch
- [ ] Erscheint nicht über einem Hinweis oder einer anderen Rückfrage
- [ ] Escape bricht ab
- [ ] Alle Texte übersetzt, `cargo test` grün
- [ ] Bildschirmaufnahme angesehen

[← Übersicht](README.md)
