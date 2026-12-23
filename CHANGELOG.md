# Änderungen an VisiCutR (bis 0.19 VisiCutRust)

Jede Version hat einen Abschnitt `## <Version> – <Datum>`; der Release-Workflow
übernimmt ihn als Beschreibung des GitHub-Releases.

## 1.0.7 – unveröffentlicht

- **Motive auf Reststücken platzieren:** „Reststücke erkennen“ legt die
  geladenen Motive jetzt auf Wunsch selbst auf die erkannten Reststücke.
  Gerechnet wird mit den echten Umrissen, auch bei schrägen Kanten,
  Einbuchtungen und Löchern. Die Teile kommen dicht in eine Ecke, sodass ein
  möglichst großer Rest bleibt, und parallel zu den Kanten, auch wenn das
  Reststück schräg liegt. Das Reststück lässt sich für jede Datei einzeln in
  der Liste oder per Klick auf dem Bett wählen; sonst wird das kleinste
  ausreichende benutzt. „Nicht verschieben“ lässt eine Datei liegen, die
  übrigen werden um sie herum platziert.
  Abstand und Drehung sind einstellbar.
  Gravuren und Löcher bleiben bei ihrem Teil, auch noch nicht zugeordnete.
  Was nirgends passt, liegt
  danach rechts neben dem Bett und wird gemeldet.
- **Neue Standardregel:** Schwarz und Bilder gravieren, Rot schneiden, Grün
  markieren, Blau ignorieren. Die bisherige Regel (Blau gravieren) steht
  weiter unter den Vorlagen; eigene Vorlagen und Projekte ändern sich nicht.
  Neue Elemente zum Markieren sind jetzt grün statt blau.
- **Andere Farben unter „Objektzuordnung“:** Für Objekte, die zu keiner Regel
  passen, steht dort je Farbe eine Zeile mit Gravieren, Markieren, Schneiden
  und Ignorieren. Unter der Maus sind sie auf der Arbeitsfläche umrandet.
- **„Oder“ in Regeln:** Ein Schritt kann mehrere Bedingungen mit „oder“
  verbinden. Projekte, die das nutzen (auch die neue Standardregel), öffnet
  VisiCutR erst ab dieser Fassung.
- **Schrittkarten:** Jede Karte nennt ihre Objekte nach Art und Farbe; liegt
  die Maus auf ihr, sind sie auf der Arbeitsfläche gelb umrandet. Die Karten
  stehen in der Reihenfolge des Lasers: Gravuren zuerst, Schneiden zuletzt.
- **Materialtest:** „Materialtest …“ in der Seitenleiste öffnet ein
  beschriftetes Raster aus Feldern mit verschiedener Leistung und
  verschiedenem Tempo. Das beste Feld wird per Klick zum Profil für Material
  und Stärke.
- **Schalter „Profi“:** Rasterverfahren, Auflösung, weitere Parametersätze,
  „Nur Umriss“ und Schnittreihenfolge erscheinen nur noch, wenn er an ist.
  Wer VisiCutR schon benutzt, startet mit eingeschaltetem Schalter. Geänderte
  Werte gelten auch verborgen weiter; ein Hinweis nennt sie.
- **Anleitung in der App:** „Hilfe → Anleitung“ (F1) zeigt die deutsche
  Dokumentation ohne Internet, neu mit „Erste Schritte“. Leistung, Tempo,
  Durchgänge und die Zuordnungsarten werden beim Überfahren erklärt.
- **Warnung bei ungeeignetem Material:** PVC, Vinyl, Kunstleder, PTFE, ABS,
  Faserverbundstoffe, Polystyrolschaum und Polycarbonat werden am Namen
  erkannt; die Warnung steht in der Seitenleiste, der Vorschau und vor dem
  Senden. Bei „Eigenes Material“ erscheint ein allgemeiner Hinweis.

## 1.0.6 – 22.12.2026

„Regeln“ als Standard, farbige Schrittkarten, Größe am Motiv, Winkelring
zum Drehen, laufendes Kamerabild, Kamerabild in der Vorschau und
Dezimalkomma in allen Zahlenfeldern.

- **„Regeln“ ist der Standard (geändertes Verhalten):** Geöffnete und
  hinzugefügte Dateien beginnen mit der Standardvorlage: Rot schneiden, Blau
  gravieren, Grün markieren. Objekte in anderen Farben, etwa schwarze
  Linien, werden damit nicht mehr automatisch gelasert, auch nicht mit
  `--execute`. „Gesamt“ bearbeitet wie bisher das ganze Motiv. PLF-Dateien
  und gesicherte Projekte behalten ihre Zuordnung.
- **Nicht zugeordnete Objekte** erscheinen grau auf der Arbeitsfläche.
  Seitenleiste, Vorschau und Sendedialog nennen ihre Anzahl. „Rest
  schneiden“ ergänzt einen Schritt, der sie schneidet.
- **Schritte als farbige Karten:** Gravieren, Markieren und Schneiden haben
  einen farbigen Kopf; Leistung, Tempo und Durchgänge sind immer sichtbar.
  Schritte ohne Objekte sind blass und zugeklappt.
- **Markieren ist grün** statt lila und so besser vom Blau der Gravur zu
  unterscheiden.
- **Größe am Motiv:** Breite und Höhe des gewählten Teils stehen immer
  neben dem Motiv. Ein Klick darauf öffnet „Position und Größe“.
- **Drehen mit Winkelring:** „Drehen“ in der Objektleiste oder ein Klick
  auf den runden Anfasser zeigt einen Winkelring um das Motiv, wie in Bambu
  Studio. Ziehen rastet innen an den Ankerstrichen alle 45°, an der Skala
  und außen alle 5°, mit Umschalt alle 15°. Andere Winkel lassen sich
  eintippen. Der Winkel gilt gegenüber der ursprünglichen Zeichnung; 0°
  stellt sie wieder gerade.
- **Drehen per Tastatur:** ⌘, und ⌘. (Strg+, und Strg+.) drehen um 90° nach
  links und rechts. Die Einstellungen öffnen sich dafür jetzt mit ⌘E
  (Strg+E).
- **Drehpunkt:** Gedreht wird um die Mitte dessen, was bearbeitet wird.
  Ignorierte Objekte und leere Ränder zählen nicht mehr.
- **Projekte mit gedrehten Teilen** speichern den Winkel. VisiCutR 1.0.5
  und älter öffnen solche Projekte nicht.
- **Laufendes Kamerabild:** Liefert die Kamera-URL einen MJPEG-Stream, läuft
  das Bild von selbst. Einzelbilder lädt der Schalter „Automatisch
  aktualisieren“ mit einstellbarer Pause nach. Bei neuen Geräten ist er an
  (alle 1000 ms), eingerichtete Geräte behalten ihre Einstellung.
- **Kamerabild in der Vorschau:** Ist das Kamerabild eingeblendet, liegt es
  auch im Reiter „Vorschau“ auf dem Bett, unter der Simulation.
- **Dezimalkomma:** Zahlenfelder nehmen Punkt und Komma an. Bisher wurde
  „0,5“ verworfen.
- **Verschieben bis an den Bettrand:** Ignorierte Objekte zählen nicht mehr
  zur Bettgrenze. Das gilt auch für die Bettprüfung, das Skalieren auf den
  Bauraum und die Randhinweise für Gravuren.
- **Senden am Bettrand:** Schnitte genau an der Bettkante wurden durch
  Rundung oft als „außerhalb des Arbeitsbetts“ abgelehnt.
- **SVGs ohne Größenangabe:** Die Seite behält ihre Größe, wenn Objekte
  ignoriert oder gelöscht werden. Die übrigen Objekte wurden sonst
  verschoben und gestreckt.
- **„Bad length“ am Laser ohne „Alles in eine Datei“:** Bei mehreren
  Aufträgen kam die Verbindung für den zweiten, während der Laser den
  ersten noch las. Er brach den ersten dann mit „Bad length“ ab und legte
  keinen zweiten an. Jetzt wartet VisiCutR nach jedem Auftrag, auf den noch
  einer folgt, bis der Laser die Verbindung schließt (höchstens 30 s), und
  sendet den nächsten erst 2 s danach. Ein einzelner Auftrag wird wie
  bisher sofort abgeschlossen.

## 1.0.5 – 09.12.2026

PDF-Seitenwahl, Nesting über alle Dateien, Mehrfachauswahl bei der
Objektzuordnung, neue Kamera im FAU FabLab und Korrekturen aus dem Audit
von 1.0.4.

- **PDF-Import mit Seitenwahl:** Bei PDF-Dateien mit mehreren Seiten
  fragt ein Dialog, welche Seite importiert wird, und zeigt jede Seite als
  Vorschau mit ihrer Größe in mm. Die Wahl gilt für die Sitzung, auch beim
  Neu laden. Eine Seite, an der die Vorschau scheitert, bleibt ohne Bild;
  die übrigen werden trotzdem gezeigt.
- **Nesting über alle geladenen Dateien:** Das Nesting ordnet alle
  geöffneten Dateien gemeinsam an, nicht nur das gewählte Teil. Jede Datei
  wird dabei als Ganzes platziert, ihre Objekte behalten ihre Anordnung.
  Eine einzelne Datei wird weiter Objekt für Objekt verschachtelt.
  Standardmäßig bleibt 1 mm Abstand zwischen den Teilen.
- **Mehrere Objekte gemeinsam zuordnen:** In der Objektzuordnung
  „Einzeln“ lassen sich mehrere Objekte wählen, in der Liste (Klick,
  ⌘/Strg-Klick, Shift-Klick) oder direkt auf der Arbeitsfläche. Die
  Zuordnung gilt dann für alle gewählten Objekte.
- **Kamera im FAU FabLab:** Das mitgelieferte Gerät nutzt die neue
  Kamera-Adresse und die Kalibrierung der Raspberry Pi Camera v3. Bereits
  eingerichtete Geräte behalten ihre eigenen Einstellungen.
- **PDF-Import drehte sich im Kreis:** Nach der Seitenwahl und „Alles
  importieren“ oder „Nur Zeichenfläche“ fragte der Import erneut nach der
  Seite und danach wieder nach dem Überstand.
- **Verschieben:** Ausgeblendete Teile einer Zeichnung (z. B. eine
  Bildunterschrift neben einer PDF-Seite bei „Nur Zeichenfläche“) zählen
  nicht mehr zur Größe. Das Motiv ließ sich sonst nicht bis an den
  Ursprung schieben.
- **Seitenleiste:** Lange Dateinamen werden mit „…“ gekürzt und
  verbreitern die Leiste nicht mehr.

Korrekturen aus dem Audit von 1.0.4.

- **Nur Zeichenfläche heißt nur Zeichenfläche:** Ragt eine Zeichnung über
  ihre Seite hinaus und wird „Nur Zeichenfläche“ gewählt, wird alles
  außerhalb der Seite jetzt abgeschnitten. Bisher zeigte die Arbeitsfläche
  nur die Seite, geschnitten und graviert wurde aber auch, was daneben lag.
  Ein Objekt bündig am Seitenrand bleibt mit seiner ganzen Linie erhalten.
  Dasselbe gilt beim Hinzufügen und beim Neu laden von Teilen. Drehen,
  Anordnen und Verschachteln rechnen nur noch mit dem sichtbaren Teil.
- **Windows:** VisiCutR hat wieder 16 MB Stack für den Hauptthread. Eine
  präparierte SVG mit einer langen `<use>`-Kette beendete das Programm beim
  Öffnen.
- **Grenze für vervielfachte Inhalte:** Eine SVG, deren `<use>`-Verweise
  mehr als 64 MB Inhalt ergeben, wird mit einer Meldung abgelehnt. Bisher
  konnte eine kleine Datei das Programm minutenlang blockieren und
  Gigabytes an Speicher belegen.
- **Bilder beim Import:** Verweist eine SVG viele Male auf dieselbe große
  Bilddatei, wird sie nur einmal gelesen. Was nicht mehr in die 20 MB passt,
  wird gar nicht erst gelesen. Mehr als 1000 Bildverweise werden nicht
  nachgeschlagen.
- **Höchstens 1000 Teile je Projekt:** Projektdateien mit mehr Teilen
  werden abgelehnt. Gleiche Teile teilen sich in der Vorschau ein Bild,
  auch direkt nach dem Öffnen.
- **Kameraserver:** Ohne Anmeldung beantwortet er nur noch Anfragen an eine
  IP-Adresse, an `localhost` oder an einen mit `--allow-host NAME`
  genannten Rechnernamen. Eine Website konnte sonst per DNS-Rebinding das
  Kamerabild lesen. Wer den Server ohne Anmeldung im Netz betreibt und in
  VisiCutR einen Rechnernamen als Kamera-URL eingetragen hat, ergänzt
  `--allow-host` mit diesem Namen.

Korrekturen aus der Nachprüfung zum Audit von 1.0.4.

- **Abschneiden am Bettrand wird neu gefragt, wenn sich das Teil ändert:**
  Die Zustimmung gilt für die Zeichnung und den Überstand, für die sie
  gegeben wurde. Nach Anordnen, Drehen, Neu laden, anderem Text oder wenn
  das Teil weiter über das Bett ragt als zuvor, fragt VisiCutR wieder nach.
  Bisher fielen dann Kopien oder Seiten des Teils ohne Rückfrage aus dem
  Auftrag.
- **Neu laden behält die Wahl beim Import:** Ein Teil, das mit „Alles
  importieren“ geholt wurde, wird beim Neu laden nicht mehr still auf die
  Seite beschnitten. Nur Teile, die mit „Nur Zeichenfläche“ beschnitten
  wurden, werden wieder beschnitten.
- **Grenze für vervielfachte Inhalte, Lücken geschlossen:** Eingebettete
  SVG-Bilder zählen jetzt in jeder Schreibweise der `data:`-URI mit.
  Marker zählen je Stützpunkt des Pfades, an dem sie stehen.
- **Vorschau vieler Teile:** Alle Vorschaubilder eines Projekts teilen sich
  ein Budget von 256 MB. Ab 26 verschiedenen Teilen werden sie kleiner
  gezeichnet. Eine Projektdatei mit 1000 verschiedenen Teilen verlangte
  beim Öffnen 10 GB.
- **Nur Zeichenfläche:** Der Beschnitt sitzt auch bei Zeichnungen mit
  `preserveAspectRatio` ungleich `xMidYMid meet` richtig; dasselbe gilt für
  „Alles importieren“.
- **Einfügen aus der Zwischenablage:** Die Quelldatei für „Neu laden“ und
  der Bildordner eines parametrischen Teils werden nur übernommen, wenn
  ein Teil des Projekts sie schon benutzt.
- **Abhängigkeiten:** `clipboard-win` 5.5.0, `async-executor` 1.14.1,
  `pin-project-lite` 0.2.19 (die bisherigen Versionen waren zurückgezogen)
  und `tokio` 1.54.1.

## 1.0.4 – 01.12.2026

Motive größer als der Bauraum, Kamera v3 und Korrekturen aus dem
Testbetrieb.

- **Motiv größer als der Bauraum:** Ragt die Zeichnung über das Bett
  hinaus, fragen Senden, Export und Vorschau nach: „Akzeptieren und
  abschneiden“ lasert nur den Teil auf dem Bett (Vektorpfade werden am
  Bettrand gekappt, Gravuren beschnitten), „Auf Bauraum skalieren“
  verkleinert alle Teile gemeinsam, „Ablehnen“ bricht ab. Der Überstand
  bleibt auf der Arbeitsfläche sichtbar und ist rot schraffiert; die
  Lineale reichen bis zum Rand des Motivs. Die Zustimmung gilt nur für
  die Teile, für die sie gegeben wurde; ein weiteres Teil, eine Kopie
  oder eine neu geöffnete Zeichnung fragt erneut. Wird dabei eine Gravur
  beschnitten, auch im Rand, den der Laserkopf für den Zeilenversatz
  braucht, zeigt die Arbeitsfläche diesen Rand orange, und vor dem
  Senden kommt eine eigene Rückfrage mit der Empfehlung, abzubrechen und
  das Motiv nach innen zu schieben. „Auf Bauraum skalieren“ lässt
  diesen Rand frei, statt die Gravur an x = 0 zu schieben.
- **Gravur zu nah am Bettrand:** Liegt eine Gravur so nah am linken oder
  rechten Rand, dass der Zeilenversatz keinen Platz hat, fragen Senden,
  Export und Vorschau vorher nach: „1 mm vom Rand versetzen“ oder „Nicht
  versetzen“. Bisher kam erst beim Vorbereiten die Fehlermeldung.
- **Dialoge verschiebbar:** Hinweise und Rückfragen lassen sich mit der
  Maus an Fläche oder Text greifen und verschieben, etwa um die
  Schraffur dahinter zu sehen. Sie bleiben im Fenster und öffnen beim
  nächsten Mal wieder mittig.
- **Kamera:** Objektivprofil „Raspberry Pi Camera v3“ statt v2. Die
  Kalibrierung merkt sich die Bildgröße; Bilder anderer Größe werden mit
  einem Hinweis zum Neukalibrieren abgelehnt. Erkannte Passmarken sagen
  die Lage der Kreuze voraus, die Passmarkenerkennung findet auch Ringe
  im Schatten.
- **Skalieren:** Das Prozentfeld zeigt den Maßstab zur Originalgröße und
  wirkt erst nach Enter; vorher wurde jede getippte Ziffer sofort
  angewendet.
- **Bedienung:** Materialliste filtert getippten Text; offene Listen und
  Menüs bekommen die Tasten statt des Motivs, die Rücktaste löscht nur
  noch auf dem Mac; Start immer mit leerem Auftrag (der ungesicherte
  Stand bleibt unter „Zuletzt geöffnet“); die Vorschau zeigt zuerst das
  fertige Teil.
- **Lineale** bleiben beim Zoomen und Scrollen am Rand des Ausschnitts;
  die Nullmarke an der Ecke ist nicht mehr halb abgeschnitten.
- **Dialoge** sehen einheitlich aus und liegen nie übereinander
  (Richtlinie: docs/UI-Hinweise.md).
- **Korrekturen aus dem Audit von 1.0.3:**
  - Senden geht an den gewählten Lasercutter, auch wenn vorher ein
    Geräteentwurf offen war.
  - Ein fertig erzeugtes parametrisches Teil übernimmt nur noch seine
    Zeichnung und Lage, nicht inzwischen geänderte Einstellungen von
    früher.
  - Werkzeugfenster sind gesperrt, solange im Hauptfenster eine
    Rückfrage offen ist. Hat sich das Projekt seit der Vorbereitung
    geändert, sendet „Senden“ nicht, sondern bittet um erneutes Senden.
  - Die Prüfung auf den Umfang der Rotationsachse zählt die Zeichnung,
    nicht nur die Seite.
  - Entf, Pfeiltasten und Widerrufen wirken nur noch im Reiter
    „Vorbereiten“.
  - Änderungen an Material, Laserwerten, Zuordnung, Rotationsachse und
    Name bekommen einen eigenen Widerrufen-Schritt; Widerrufen setzt sie
    nicht mehr still mit zurück.
  - Die FabLab-Übernahme behält die eigene Kamerakalibrierung.
  - Projektdateien lösen unter Windows auch über `\??\UNC\…` und
    ähnliche Pfade keine Netzwerkverbindung mehr aus. Zeichnungen, die
    selbst auf einem Netzlaufwerk liegen, betten ihre relativ
    verknüpften Bilder wieder ein.
  - SVG-Dateien: Die Entity-Prüfung liest die DTD wie der Parser und
    bleibt auch bei vielen Entities schnell. Die Bildgrenze gilt auch für
    JPEG-Dateien mit irreführendem Kopf.
  - Rasterbilder über 64 Megapixel werden beim Import mit einer Meldung
    abgelehnt, statt ein leeres Teil zu ergeben; verknüpfte Bilder, die
    nicht gezeichnet würden, werden mit Hinweis nicht eingebettet. Große
    GIF-Dateien werden als PNG übernommen.
  - G-Code: `G10`, `G28`, `G30` und `G53` mit Koordinaten ergeben keine
    Schnittlinie mehr, sondern einen Hinweis.
  - Auch die Größe einer Zeichnung, ein neues Teil und die SVG aus dem
    PDF-Import werden vor dem Lesen geprüft.
  - Windows: Dateinamen wie `COM¹` oder `LPT²` aus PLF-Archiven gelten
    als Gerätenamen.
  - `--execute` sendet nicht mehr, wenn das Öffnen abgebrochen wurde
    (auch beim Lesen und bei „Zeichnung größer als die Zeichenfläche“)
    oder eine der Dateien nicht gelesen werden konnte. Ein wartendes
    Senden oder Exportieren entfällt, wenn ein anderes Projekt geöffnet
    wird.
  - Die Felder unter „Skalieren“ ändern die Größe nicht mehr schon beim
    Aufklappen und zeigen nach Drehen oder Spiegeln weiter den Maßstab zur
    Originalgröße statt 100 %.
  - „FAU wiederherstellen“ fragt vorher nach.
  - „Text bearbeiten“ trifft auch nach dem Löschen eines Teils das
    richtige Textteil.
  - Der Export übernimmt eben getippte Maschinenwerte wie das Senden.
  - Ein Anfasser ändert nach dem Wechsel des Teils nicht das neue; ein
    begonnenes Umbenennen endet beim Öffnen eines anderen Projekts; eine
    gehaltene Pfeiltaste ergibt einen Widerrufen-Schritt.
  - Abhängigkeiten werden auch auf Lizenzen und Herkunft geprüft, dazu
    wöchentlich; jedes Paket enthält `THIRD-PARTY-LICENSES.txt` mit den
    Lizenzen aller gelinkten Crates.
  - Release-Ablauf: Ein Entwurf eines abgebrochenen Laufs wird beim
    nächsten Lauf fertig veröffentlicht; Dateien eines veröffentlichten
    Releases werden nicht mehr überschrieben. Zeilenenden im Repository
    einheitlich LF (`.gitattributes`).
  - Dokumentation: Kamerasuche, Kameraserver (`--bind`,
    `--password-file`), „Motiv größer als der Bauraum“ und
    Objektzuordnung beschreiben das tatsächliche Verhalten. Mindestversion
    von Rust ist 1.90, die Version, mit der gebaut und getestet wird.

## 1.0.3 – 24.11.2026

Sicherheits- und Stabilitätsrelease nach dem Audit von 1.0.2 und seiner
Nachprüfung.

- **Widerrufen und Zielgerät:** Widerrufen übernimmt Adresse und
  Maschinenwerte des gewählten Lasercutters, nicht die des vorher
  gewählten.
- **Dateien aus fremder Hand:** Projektdateien öffnen keine
  Netzwerkpfade mehr. SVG-Dateien mit Entities, die Elemente enthalten
  oder sich stark ausdehnen, werden abgelehnt, auch hinter Kommentaren.
  Eingebettete Bilder, gzip-SVG, `.parameters`, DXF und EPS haben
  Größen-, Tiefen- und Zeitgrenzen, statt die App aufzuhängen oder zu
  beenden.
- **Senden:** Während eine Datei gelesen oder ein parametrisches Teil
  erzeugt wird, ist Senden gesperrt; Ergebnisse ändern das Projekt nicht
  mehr unter einer offenen Sende-Bestätigung. Lesen im Hintergrund lässt
  sich abbrechen. Der Encoder prüft jede Position gegen das Arbeitsbett.
- **Kamera:** Gefundene Kameras werden nur per Klick übernommen, die
  Anmeldung nur für denselben Rechner; Kamera-Adressen nur über
  http(s). Der Kameraserver lauscht ohne Anmeldung nur auf 127.0.0.1
  und liest das Passwort auf Wunsch aus einer Datei.
- **Windows:** Relativ verknüpfte Bilder in SVG-Dateien werden wieder
  eingebettet.
- **Oberfläche:** Hover-Umrisse, Vektorisieren, parametrische Teile,
  Export und Senden rechnen im Hintergrund; ein Widerrufen-Schritt je
  Geste; EPS geht nur nach Freigabe in den Einstellungen an Ghostscript;
  „FAU wiederherstellen“ sichert die eigene Bibliothek als
  `materials.json.bak`; Dateien werden atomar gespeichert.
- **Abhängigkeiten:** TLS- und Zip-Bibliotheken aktualisiert;
  `cargo deny` prüft Schwachstellen in der CI.

## 1.0.2 – 23.11.2026

Laserwerte lassen sich direkt als Materialprofil sichern (#10).

- **Als Profil sichern:** Weichen Leistung, Geschwindigkeit oder
  Durchgänge in der Bearbeitung vom Materialprofil ab oder gibt es für
  Material, Stärke und Verfahren noch keines, sichert ein Knopf die Werte
  als Profil in der Materialbibliothek. Ein eigenes Material wird dabei
  aufgenommen; beim gesamten Motiv bleiben weitere Parametersätze eines
  Profils erhalten.
- **Hinweise lesbarer:** Erklärende Hinweise in Materialien,
  Gerätedialog, Bearbeitung und Vorschau stehen in der normalen
  Hinweisschrift statt in der kleinsten Schrift.
- **Intern:** Fehler als eigene Typen statt Text, App-Zustand in
  Gruppen gebündelt, lange Funktionen zerlegt und weniger `unwrap`.

## 1.0.1 – 04.11.2026

Überarbeitete Objektleiste: eigenes Skalieren-Feld und klarere Felder für
Position und Größe.

- **Skalieren:** Neues Symbol in der Objektleiste mit Aufklappfeld wie in
  Bambu Studio: Faktor in % (steht danach wieder auf 100 %) und Größe in mm
  für X und Y. Der Bezugspunkt aus „Position und Größe“ bleibt stehen.
- **Zentrieren entfernt:** Das Symbol „Motiv auf dem Arbeitsbett
  zentrieren“ ist nicht mehr in der Objektleiste.
- **Position und Größe:** X und Y stehen in der oberen Zeile, B und H
  darunter, sodass Tab von X nach Y springt. X (rot), Y (grün), B (blau)
  und H (violett) sind farbig beschriftet.
- **Seitenverhältnis:** Ein gezeichnetes Kettensymbol (verbunden bzw.
  getrennt) ersetzt das Emoji; unter Skalieren steht dieselbe Kette statt
  eines Kontrollkästchens.
- **Aufklappfelder:** Gleicher Rand ringsum, Breite nach Inhalt;
  Auswahllisten öffnen so breit wie ihr Feld.

## 1.0.0 – 29.10.2026

Genauere und schnellere Kamerakalibrierung und ein aufgeräumter
Gerätebereich.

- **Kalibrierkreuze:** Neue Kalibrierungen legen das Raster aus 5 × 3
  Kreuzen bis 20 mm an den Rand des Betts, sodass fast die ganze
  Laserfläche zwischen Kreuzen liegt. Ältere Kalibrierungen mit 50 mm Rand
  behalten ihre Punkte; „5 × 3 Kreuze“ unter Anordnung setzt das neue
  Raster.
- **Genauigkeit:** Neben „Kalibrierung“ steht ab 5 Punkten der größte
  Restfehler der Kalibrierkreuze in mm.
- **Schnelleres Kamerabild:** Entzerrung und Passmarkensuche laufen auf
  allen Kernen; ein 6-MP-Bild braucht etwa 40 ms statt 260 ms, bei
  unveränderten Ergebnissen.
- **Gerätebereich:** Unter dem Gerätenamen steht nur noch die Bettgröße;
  Hostname und Port stehen in den Einstellungen.
- **Objektivkalibrierung mit Schachbrett:** `visicutr-lenscal` ist
  entwickelt, aber abgeschaltet und nicht in den Paketen: Auf der
  FAU-Laserkamera erhöhte die Kalibrierung aus `calibration.npz` den Fehler
  (≈ 0,3 mm → ≈ 1,1 mm); die Kreuze bestimmen die Verzeichnung genauer.

## 0.25.0 – 29.10.2026

Stempel-Schulter für Gravuren, ein aufgeräumtes Repository und neue
Erkenntnisse aus Firmware und Treiber des iLaser 4000.

- **Stempel-Schulter:** Neue Rasteroption beim Gravieren und bei der
  3D-Gravur (0 … 3 mm, Standard aus), wie „Stempel/Offset“ im
  LTT-Windows-Treiber. Neben stehenbleibenden Flächen steigt die Leistung
  über diese Breite gleichmäßig an, sodass Buchstaben schräge, stabile
  Flanken bekommen statt senkrechter Kanten. Bei 3D-Gravur ändert sich die
  Leistung je Pixel, bei Halbton-Rasterung die Punktdichte; mit
  „Schwellwert 50 %“ wirkt die Schulter nicht. Bestehende Projekte bleiben
  unverändert. Am Gerät noch nicht erprobt.
- **Repository:** Es enthält nur noch VisiCutR, mit der App im Stamm, einer
  englischen README mit Bildschirmfotos und der Dokumentation unter `docs/`.
  Die Java-Quellen für den Byte-Vergleich liegen im Tag `java-reference`.
- **Gerätedokumentation (`docs/LTT-Protokoll.md`):** Die Firmware des
  iLaser 4000 (8.20b und 8.23b) versteht `ZA`/`ZR`/`ZO` für die Z-Achse
  (Schritte von 0,001 mm, Nullpunkt nach dem Autofokus), `ESC A`
  (Ausgangsregister), `ESC f` (Pulsbetrieb je Stift) und `ESC I`
  (Infoblock), aber nicht `ESC K`. `ESC P` ist unter 128 der Pulsabstand,
  darüber die PPI (bis 4000). Die Treibervarianten `_S` (1000 DPI) und `_C`
  (4000 DPI) unterscheiden sich nur im Treiber, nicht in der Firmware.
  Beschrieben ist auch die Stempelfunktion des Treibers. Die Druckluft wird
  nicht weiter verfolgt, weil ihr Ausgang am Gerät unbekannt ist.

## 0.24.0 – 29.10.2026

Korrekturen aus dem Byte-Vergleich mit Java-VisiCut: Die Seite darf über
den Bettrand ragen, VisiCut-Projekte und LaserScripts kommen an wie in
VisiCut, „Nur Umriss“ behält Löcher.

- **Bettrand:** Nur die Zeichnung muss im Arbeitsbett liegen, nicht die
  ganze Seite, wie in VisiCut. Eine A4-Seite aus Inkscape mit einer kleinen
  Zeichnung lässt sich damit bis an den unteren und rechten Bettrand
  schieben; Ziehen, Pfeiltasten und „Zentrieren“ richten sich nach der
  Zeichnung, und das Senden lehnt solche Aufträge nicht mehr ab.
- **VisiCut-Projekte (PLF):** Eine geöffnete PLF liegt am Bettursprung wie in
  VisiCut; bisher waren alle Teile um die Lage des vorigen Motivs verschoben
  (in einem neuen Projekt 10 mm nach rechts und unten). DXF-Teile einer PLF
  liegen jetzt richtig; bisher waren sie um die Höhe der Zeichnung zu tief,
  bei negativen Koordinaten seitlich verschoben und bei Zeichnungen in Zoll
  falsch skaliert.
- **LaserScript:** Leistung und Geschwindigkeit, die ein Skript mit
  `set("power", …)` und `set("speed", …)` setzt, gelten für die folgenden
  Linien, die Linien laufen in der Reihenfolge des Skripts und liegen auf
  ganzen Maschinenpixeln, wie in VisiCut. Die mitgelieferten Leistungs-,
  Geschwindigkeits- und Fokustestmuster lasern damit wie dort; bisher galten
  überall die Werte des Schritts. Der Import weist darauf hin; in der
  Objektliste steht ein Skript als mehrere Objekte „LaserScript“.
- **Nur Umriss:** Ein Rahmen oder Ring, der als ein Pfad mit Loch gezeichnet
  ist (Inkscape: `fill-rule:evenodd`), behält im Umriss sein Loch, auch ohne
  Füllung; bisher wurde nur die Außenkante geschnitten. Die Umrisse beginnen
  an derselben Ecke und laufen in dieselbe Richtung wie in VisiCut.
- **LTT-Ausgabe:** Aufträge mit mehreren Schritten senden die Pulsrate
  (`ESC P`) nur einmal wie VisiCut, nicht zu Beginn jedes Schritts.
- **Byte-Vergleich mit Java-VisiCut:** 878 Vergleiche statt 249, darunter die
  Reihenfolgen „Wie in der Datei“, „Nächster Pfad“ und „Kleinste zuerst“, die
  Rotationseinheit, Zuordnungen nach Farbe, Breite, Typ und Ebene, „Nur
  Umriss“, gemischte Verfahren, VisiCut-Projekte sowie VisiCuts Beispiele für
  parametrische SVG und LaserScript; 772 sind byte-gleich, die übrigen sind
  begründet (`scripts/java-parity/AUDIT-2026-10-28.md`).

## 0.23.0 – 28.10.2026

Die Schriftauswahl zeigt jede Schrift in ihrer eigenen Schrift und jeden
Namen nur noch einmal.

- **Schriftauswahl:** Jede Schrift steht in der Liste in ihrer eigenen
  Schrift. Geladen werden nur die gerade sichtbaren Einträge, wer die Liste
  nicht öffnet, braucht keinen zusätzlichen Speicher. Sehr große Schriftdateien
  (über 15 MB, vor allem chinesische, japanische und koreanische Schriften)
  stehen in der normalen Schrift da, ebenso alle weiteren, sobald insgesamt
  150 MB Schriften geladen sind. Jede Schrift erscheint
  nur noch einmal unter ihrem englischen Namen; die übersetzten Namen
  (russisch, japanisch, chinesisch …) standen bisher zusätzlich in der Liste,
  teils als Kästchen.

## 0.22.0 – 28.10.2026

Bearbeitbarer Text, Kopieren und Einfügen von Teilen, Platzierung im
sichtbaren Ausschnitt, Anbindung an Illustrator und CorelDRAW sowie die
Korrekturen aus der Prüfung von 1.0.0-rc.2 (Lasersicherheit, Import,
Kameraserver).

- **Illustrator und CorelDRAW:** Ein Skript für Adobe Illustrator (CS5.1 oder
  neuer) und ein VBA-Makro für CorelDRAW (2017 oder neuer, Windows) schicken
  die Zeichnung oder die Auswahl an ihrer Lage auf der Seite wie die
  Inkscape-Erweiterung an VisiCutR; Texte werden dabei zu Pfaden. Gespeichert
  werden sie unter Einstellungen → Software-Add-ins, im Windows-Download
  liegen sie unter `illustrator-script/` und `coreldraw-macro/`. VisiCutR legt
  dafür bei jedem Start seinen Programmpfad im Einstellungsordner ab.
- **Schriftprobe:** Beim Überfahren einer Schrift im Auswahlfeld (Text,
  Schild) zeigt ein Tooltip den eingegebenen Text in dieser Schrift. Nicht
  mehr in der Liste stehen Schriften, die keine Buchstaben zeichnen: die
  privaten macOS-Systemschriften mit Punkt am Anfang (etwa „.SF NS“),
  Emoji- und Symbolschriften wie Wingdings sowie Schriften in der alten
  Windows-Symbolkodierung (etwa die AutoCAD-Schriften). Mit ihnen erschien
  der Text bisher in einer Ersatzschrift oder gar nicht.
- **Teile kopieren und einfügen:** ⌘C/Strg+C kopiert das gewählte Teil,
  ⌘V/Strg+V fügt es im sichtbaren Ausschnitt ein (an der nächsten freien
  Stelle), ⌘F/Strg+F genau an seiner ursprünglichen Stelle. Das Teil
  behält Zuordnung und Laserwerte; ein Text bleibt bearbeitbar. Über die
  Zwischenablage geht es auch in ein anderes VisiCutR-Fenster. Die Befehle
  stehen auch im Rechtsklick-Menü des Teils, Einfügen auf einer freien
  Stelle der Arbeitsfläche.
- **Text bleibt bearbeitbar:** Ein Rechtsklick auf einen Text auf der
  Arbeitsfläche öffnet „Text bearbeiten …“ mit Text, Schrift und
  Einstellungen; „Übernehmen“ erzeugt die Umrisse an derselben Stelle neu.
  Der Text wird im Projekt mitgespeichert. Wechselt die Bearbeitung (etwa
  von Gravieren auf Schneiden), gelten die Laserwerte aus dem Materialprofil.
  Gedreht oder gespiegelt bleibt der Text bearbeitbar und behält dabei seine
  Lage; nur im Motiv vervielfältigt oder mit anderem ergänzt wird er eine
  feste Grafik.
- **Text, Formen und Schilder im sichtbaren Ausschnitt:** Die Felder X und Y
  in den Werkzeugfenstern entfallen. Neue Elemente erscheinen in der Mitte
  des gerade sichtbaren (gezoomten) Teils der Arbeitsfläche; liegt dort
  schon etwas, an der nächsten freien Stelle im Ausschnitt. Alle
  Eingabefelder der Werkzeugfenster sind weiß hinterlegt; Zahlenfelder
  hatten bisher den grauen Fensterhintergrund. Die Kästchen „Fett“ und
  „Kursiv“ sind selbst fett bzw. kursiv beschriftet.
- **Leistung unter 0,1 %** wird wie in Java-VisiCut mit 0,1 % gesendet statt
  abgelehnt; die FAU-Profile für Papier und Thermopapier sind damit nutzbar.
- **Gravurzeilen außerhalb des Betts** werden abgelehnt, statt in Y
  überzulaufen.
- **Drehen um freie Winkel** wächst den Rahmen nicht mehr bei jeder Drehung;
  das Motiv lag sonst nach wenigen Drehungen angeblich außerhalb des Betts.
- **Beenden** fragt nach ungesicherten Änderungen an der Materialbibliothek
  und sichert offene Gerätewerte.
- **Neue Schritte** übernehmen die Durchgänge aus dem Profil statt vom Motiv;
  Widerrufen beginnt beim Öffnen, Importieren und Neuanlegen von vorn;
  ⌘R/Strg+R lädt die Teile wirklich neu.
- **Robuster Import:** Dateien werden im Hintergrund gelesen, das Fenster
  bleibt bedienbar. Skripte und PDF-Seiten laufen in einem Hilfsprozess mit
  Zeit- und (unter Linux) Speichergrenze; eine Datei samt Inhalt hat
  zusammen höchstens 90 s. Grenzen für Zip-Archive, Verschachtelungstiefe von
  XML und DXF-Blöcke verhindern, dass präparierte Dateien VisiCutR beenden.
  SVG-Dateien öffnen keine Netzwerkpfade; Bilder von außerhalb des Ordners
  werden gemeldet.
- **Kameraserver** mit Fristen, Größengrenzen und optionaler Anmeldung
  (`--user`, `--password`); das Kamerapasswort in der Geräteliste ist nur
  für den eigenen Benutzer lesbar.

## 0.21.0 – 28.10.2026

Stabile Version mit dem Stand von 1.0.0-rc.2 für alle, die keine
Release-Kandidaten nutzen. Der Vergleich mit Java-VisiCut steht bei
1.0.0-rc.1.

- **Parametrische Teile einstellen** wie in Java-VisiCut: Für `.psvg`- und
  `.parametric.svg`-Teile zeigt die Seitenleiste ein Feld je Parameter (mit
  Grenzen, Auswahllisten und Beschriftungen aus der Vorlage); die Grafik wird
  bei jeder Eingabe neu erzeugt und bleibt an ihrem Platz. Parametrische Teile
  in PLF-Dateien werden beim Öffnen eigene Teile an ihrer Stelle; Lage,
  Drehung und Maßstab aus der PLF-Datei bleiben erhalten.
- **FabLab-Einstellungen vollständig:** „Herunterladen“ übernimmt neben den
  Lasercuttern auch Materialien mit Laserwerten und die Zuordnungen; ein
  Dialog fragt, was übernommen wird. Auf Wunsch prüft VisiCutR wie
  Java-VisiCut einmal am Tag beim Start, ob das FabLab eine neue Fassung hat.
  Laserprofile mit mehreren Parametersätzen kommen mit: gleiche Sätze
  hintereinander als Durchgänge, die übrigen als weitere Parametersätze. Der
  Hinweis nennt den Einstellungs-Server (bisher „Labor-Einstellungen“).
- **Sicherer ohne Materialprofil:** Gravieren und 3D-Gravur starten wie
  Markieren mit 0 % Leistung, wenn das Material kein Profil dafür hat, statt
  die Schneidwerte zu übernehmen.
- **Mehrstufiges Widerrufen:** Widerrufen und Wiederholen über bis zu 50
  Schritte statt nur einem.
- **Befehlszeile wie Java-VisiCut:** `--laserdevice`, `--material`,
  `--thickness` und `--execute` (zeigt gleich die Sende-Bestätigung) sowie
  `--version`; auch an ein bereits laufendes Fenster.
- **Hilfe** im Datei-Menü: Anleitung (F1), Tastenkürzel, Fehler melden und
  Über VisiCutR.
- **Neu laden** (Datei-Menü, ⌘R/Strg+R): Teile merken sich ihre Datei und
  lassen sich nach Änderungen etwa in Inkscape neu einlesen; Lage, Maßstab und
  Zuordnung bleiben.
- **Aus Inkscape aktualisieren:** Schickt die Inkscape-Erweiterung eine
  Zeichnung, die schon als Teil gleichen Namens im Projekt liegt, ersetzt
  VisiCutR nur dessen Grafik; Lage, Maßstab und Zuordnung bleiben (neue
  Option `--update`). Die Erweiterung unter Einstellungen → Allgemein neu
  installieren.
- **Zoom 1:1** (⌘1/Strg+1, Knopf „1:1“): Originalgröße bei 96 dpi; Zoom
  jetzt bis 800 %.
- **Sende-Bestätigung** im Stil der Hinweise: Gerät und Gesamtzeit oben, je
  Schritt Verfahren, Werte, Zeit und die Datei, die am Gerät erscheint.
- **Werkzeugfenster wie die Sende-Bestätigung:** Text, Form, Schild, Kopien
  und Nesting mit Rahmen in der Akzentfarbe, Feldern wie in der Seitenleiste
  und „Abbrechen“ / „Einfügen“ rechts unten. Formen werden über gezeichnete
  Symbole gewählt. Zusatzfenster werden wieder kleiner, wenn ihr Inhalt
  schrumpft.
- **Text, Formen und Schilder als eigene Teile:** Jedes neu erstellte Element
  wird ein eigenes Teil mit den Werten aus dem Materialprofil, statt im
  gewählten Teil zu landen. Würde es auf etwas Vorhandenem liegen, kommt es
  rechts daneben (sonst darunter).
- **Überlappende Teile anklicken:** Ein Klick auf eine Stelle, an der ein
  anderes Teil unter dem gewählten liegt, wählt dieses; Ziehen verschiebt
  weiter das gewählte.
- **Lesbarer:** Erläuterungen in Fließtextgröße; „1 Auftrag“ statt
  „1 Einzelaufträge“.
- **Update-Prüfung** kennt Vorabversionen.

## 1.0.0-rc.2 – 22.10.2026

Zweiter Release-Kandidat für VisiCutR 1.0 mit Korrekturen aus den ersten
Tests. Der Vergleich mit Java-VisiCut steht bei 1.0.0-rc.1.

- **Werkzeugfenster wie die Sende-Bestätigung:** Text, Form, Schild, Kopien
  und Nesting mit Rahmen in der Akzentfarbe, Titel mit Symbol, Feldern wie in
  der Seitenleiste (Einheit im Feld) und „Abbrechen“ / „Einfügen“ rechts
  unten. Formen werden über gezeichnete Symbole gewählt statt über Wörter.
  Zusatzfenster werden wieder kleiner, wenn ihr Inhalt schrumpft (etwa beim
  Wechsel von Rechteck auf Vieleck).
- **Text, Formen und Schilder als eigene Teile:** Liegt schon etwas auf dem
  Bett, wird jedes neu erstellte Element ein eigenes Teil. Ein zweites Schild
  landete bisher im gewählten Teil und ließ sich nur mit dem ersten zusammen
  verschieben. Neue Teile bekommen die Werte aus dem Materialprofil. Würde
  ein neues Element auf etwas Vorhandenem liegen, kommt es rechts daneben
  (sonst darunter), damit beide anklickbar bleiben.
- **Überlappende Teile anklicken:** Ein Klick auf eine Stelle, an der ein
  anderes Teil unter dem gewählten liegt, wählt dieses; Ziehen verschiebt
  weiter das gewählte.
- **FabLab-Einstellungen** heißen jetzt so statt „Labor-Einstellungen“; der
  Hinweis nennt den Einstellungs-Server, von dem sie abgerufen werden.

## 1.0.0-rc.1 – 22.10.2026

Erster Release-Kandidat für VisiCutR 1.0, die Rust-Neuentwicklung von
VisiCut für den LTT iLaser 4000 (Windows, Linux, macOS, ohne Java). Bitte am
Gerät erproben und Fehler über **Hilfe → Fehler melden …** melden.

### Gegenüber Java-VisiCut

**Wie in Java:** Import von SVG, parametrischen SVG (`.psvg`,
`.parametric.svg`) mit Parameterfeldern, PLF-Projekten, LaserScript, DXF, EPS,
PDF, G-Code und Bildern; Zuordnung Gesamt, Einzeln (Objekte) und Regeln
(Farben, Ebenen, Attribute) mit Ignorieren; Materialbibliothek mit Laserwerten
je Stärke; mehrere Parametersätze je Schritt; Gravur, 3D-Gravur, Markieren,
Schneiden mit „Kontur“; Rotationseinheit; Kamera mit Kalibrierung und
VisiCam; Bitmap-Vektorisierung; Inkscape-Erweiterung; Befehlszeile
(`--laserdevice`, `--material`, `--thickness`, `--execute`); eine Instanz;
FabLab-Einstellungen herunterladen und beim Start auf neue Fassungen prüfen;
PLF-Export für Java-VisiCut. Die LTT-Aufträge sind in der Reihenfolge
„Klassisch“ byte-gleich mit Java: 172 von 249 Grenzfällen identisch, die
übrigen Abweichungen sind in `scripts/java-parity/AUDIT-2026-10-21.md`
begründet.

**Nur in VisiCutR:** Schnittreihenfolge „Kürzeste Leerfahrten“ (Standard) und
„Doppelte Linien entfernen“; Gravurauflösung je Schritt; Text, Formen und
Schilder ohne Inkscape; Kopien im Raster und Nesting (keine, 90° oder freie
Drehung); Reststück-Erkennung im Kamerabild; mehrere Teile mit Anfassern,
Bezugspunkt, Drehen und Spiegeln; „Neu laden“ aller Teile und Aktualisieren
aus Inkscape mit gleicher Lage und Zuordnung; mehrstufiges Widerrufen;
eigene Zuordnungs-Vorlagen; ungesicherte Stände ohne Rückfrage; Zeitschätzung
mit Zeitslider; Zeilenversatz-Kalibrierung; Absicherung gegen übernommene
Schneidwerte ohne Materialprofil; fünf Sprachen; native Programme für
Windows, Linux und macOS mit Update-Hinweis.

**Anders als in Java:** Laserwerte und Rastereinstellungen gehören zum
Material und zum Schritt, statt getrennter Laserprofile; gesendet wird immer
erst nach Bestätigung im Fenster, auch mit `--execute`; `--mapping` wird wie
in Java nicht unterstützt.

**Nicht enthalten:** andere Lasercutter als der LTT iLaser 4000 (Epilog,
GRBL, Ruida …); das Kamerabild als Grafik ins Projekt übernehmen.

### Neu seit 0.20.1

- **Parametrische Teile in PLF-Dateien einstellbar:** Sie werden beim
  Öffnen eigene Teile an ihrer Stelle, mit Parametern in der Seitenleiste;
  Lage, Drehung und Maßstab aus der PLF-Datei bleiben dabei erhalten.
- **FabLab-Einstellungen vollständig:** „Herunterladen“ übernimmt neben den
  Lasercuttern auch Materialien mit Laserwerten und die Zuordnungen; ein
  Dialog fragt, was übernommen wird. Auf Wunsch prüft VisiCutR wie
  Java-VisiCut einmal am Tag beim Start, ob das FabLab eine neue Fassung hat.
  Laserprofile mit mehreren Parametersätzen kommen mit: gleiche Sätze
  hintereinander als Durchgänge, die übrigen als weitere Parametersätze.
- **Sicherer ohne Materialprofil:** Gravieren und 3D-Gravur starten wie
  Markieren mit 0 % Leistung, wenn das Material kein Profil dafür hat, statt
  die Schneidwerte zu übernehmen.
- **Parameter parametrischer Teile einstellen** wie in Java-VisiCut: Für
  `.psvg`- und `.parametric.svg`-Teile zeigt die Seitenleiste ein Feld je
  Parameter (mit Grenzen, Auswahllisten und Beschriftungen aus der Vorlage);
  die Grafik wird bei jeder Eingabe neu erzeugt und bleibt an ihrem Platz.
- **Mehrstufiges Widerrufen:** Widerrufen und Wiederholen über bis zu 50
  Schritte statt nur einem.
- **Befehlszeile wie Java-VisiCut:** `--laserdevice`, `--material`,
  `--thickness` und `--execute` (zeigt gleich die Sende-Bestätigung) sowie
  `--version`; auch an ein bereits laufendes Fenster.
- **Hilfe** im Datei-Menü: Anleitung (F1), Tastenkürzel, Fehler melden und
  Über VisiCutR.
- **Neu laden** (Datei-Menü, ⌘R/Strg+R): Teile merken sich ihre Datei und
  lassen sich nach Änderungen etwa in Inkscape neu einlesen; Lage, Maßstab und
  Zuordnung bleiben.
- **Aus Inkscape aktualisieren:** Schickt die Inkscape-Erweiterung eine
  Zeichnung, die schon als Teil gleichen Namens im Projekt liegt, ersetzt
  VisiCutR nur dessen Grafik; Lage, Maßstab und Zuordnung bleiben (neue
  Option `--update`). Die Erweiterung unter Einstellungen → Allgemein neu
  installieren.
- **Zoom 1:1** (⌘1/Strg+1, Knopf „1:1“): Originalgröße bei 96 dpi; Zoom
  jetzt bis 800 %.
- **Sende-Bestätigung** im Stil der Hinweise: Gerät und Gesamtzeit oben, je
  Schritt Verfahren, Werte, Zeit und die Datei, die am Gerät erscheint.
- **Lesbarer:** Erläuterungen in Fließtextgröße; „1 Auftrag“ statt
  „1 Einzelaufträge“.
- **Update-Prüfung** kennt Vorabversionen: Wer einen Release-Kandidaten nutzt,
  bekommt die fertige Version angeboten.

## 0.20.1 – 22.10.2026

- **Schnittgeometrie wie Java-VisiCut:** Die Transformationen vom SVG nach mm
  werden in f64 berechnet, der viewBox-Maßstab exakt aus Breite und Höhe in mm.
  Bisher verschob die f32-Rechnung von usvg bei punktreichen Dateien einzelne
  Punkte um einen 500-DPI-Pixel (0,05 mm) und änderte damit Stützpunkte und
  Geschwindigkeitsplanung der Kurven.
- **Dokumentgröße wie VisiCut** (`determineResolution`): SVG-Dateien ohne
  viewBox oder mit Größe in px bekommen 90 DPI, ab Inkscape 0.92 96 DPI, bei
  Illustrator-Exporten 72 DPI; Dateien mit mm-Größe und viewBox bleiben exakt.
  Alte Inkscape-Dateien (vor 0.92) kamen bisher 6,7 % zu klein.
- **Haarlinien:** Konturen mit `stroke-width="0"` (Konvention mancher CAD- und
  Corel-Exporte) werden wie in VisiCut geschnitten; bisher fehlten sie
  stillschweigend.
- Folgt in einem Pfad auf `Z` ein Zeichenbefehl ohne `M`, läuft die Kontur wie
  in Java2D ohne Abheben weiter. Der Gerätename wird wie in Java je
  UTF-16-Einheit gekürzt, der Overscan am Bettrand wie Java aufgerundet, die
  Kreisgrenze von 101 mm in Javas Rechenreihenfolge geprüft.
- **Bildimport:** Auflösungen aus der Datei werden auf ganze DPI gerundet
  (2835 px/m sind 72 DPI, nicht 72,009).
- Java-Vergleich: 172 von 249 Grenzfällen (SVG, Bilder, G-Code, DXF, EPS,
  PDF) sind byte-gleich mit Java-VisiCut; die übrigen Abweichungen sind in
  `scripts/java-parity/AUDIT-2026-10-21.md` begründet.

## 0.20.0 – 22.10.2026

- **Inkscape-Anbindung** wie in Java-VisiCut: Die Erweiterung „Add to
  VisiCutR“ / „Open in VisiCutR“ (Erweiterungen → Lasercut Path) schickt die
  Zeichnung oder Auswahl an VisiCutR. Installiert wird sie unter
  Einstellungen → Allgemein → Inkscape; der Download enthält sie zusätzlich
  unter `inkscape-extension/`.
- **Eine Instanz:** Ein weiterer Start (`visicutr datei.svg`,
  `visicutr --add datei.svg`) übergibt die Dateien an das laufende Fenster
  und holt es nach vorn. Unbekannte Optionen werden mit einer Hilfe
  abgelehnt.
- **Eigene Zuordnungs-Vorlagen** (Einstellungen → Job → Eigene Vorlagen):
  Regel-Schritte mit Bedingungen, Verfahren und Rest sowie die Ignorierregeln
  eines Projekts unter einem Namen sichern, umbenennen und löschen. **Vorlage
  übernehmen** listet eingebaute und eigene Vorlagen; eine davon gilt als
  **Standard für neue Projekte** beim Wechsel auf „Regeln“ (bisher immer die
  erste eingebaute). Parameter gehören nicht zur Vorlage, sie kommen weiter aus
  dem Materialprofil. **Aus VisiCut importieren …** liest Java-Zuordnungen
  (`mappings/*.xml`) einzeln oder aus einem `.vcsettings`-Archiv.
- **Neuer Name VisiCutR** mit eigenem Logo (VC mit hochgestelltem R).
  Programm `visicutr`, macOS `VisiCutR.app`, Downloads `VisiCutR-…`,
  Repository `dbambus/VisiCutR`. Der Einstellungsordner von VisiCutRust
  wird beim ersten Start übernommen. macOS nutzt jetzt dieselbe
  egui-Oberfläche wie Windows und Linux; die SwiftUI-App entfällt.
- **Reststücke erkennen** (Knopf neben **Kamera**): findet
  Materialreste im entzerrten Kamerabild und zeigt ihre Umrisse mit Fläche auf
  dem Arbeitsbett. Material wird an der Helligkeit (heller oder dunkler als
  das Bett) oder, zuverlässiger, am Unterschied zu einem gespeicherten Foto
  des leeren Betts erkannt. Einstellbar sind Schwellwert (sonst automatisch
  nach Otsu), Glättung gegen Wabe und Lamellen, Sicherheitsabstand nach innen
  und Mindestfläche; ausgeschnittene Löcher bleiben erhalten. **Als Teil
  einfügen** legt die Umrisse als Schneid-Teil an ihre Stelle (widerrufbar).
- **Dateien per Doppelklick öffnen**: Unter macOS öffnet `VisiCutR.app`
  Dateien aus dem Finder (bisher kam das Ereignis nicht an), auch bei
  laufender App; neu zugeordnet sind `.plf`, `.ls` sowie SVG, PDF, DXF und EPS
  unter „Öffnen mit“. Windows: **Einstellungen → Allgemein → Dateitypen
  zuordnen** trägt die portable EXE für das eigene Konto ein und entfernt sie
  wieder. Linux: `install-desktop.sh` im tar.gz legt Menüeintrag und
  MIME-Typen in `~/.local/share` an.
- **Kamera-Kalibrierung:** Objektivkorrektur (Profil Raspberry Pi Camera v2
  oder allgemein), Raster 5 × 3 oder 3 × 2, automatische Kreuzerkennung,
  Nachführung an VisiCam-Passmarken, Zoom; eigenes, frei verschiebbares
  Fenster mit Status als Kopfleiste.
- **Zusatzfenster** (Text, Form, Schild, Kopien, Nesting, Vektorisieren,
  Reststücke, Zeilenversatz) öffnen als eigene Fenster.
- **Nesting:** Drehen keine / nur 90° / beliebig (ganze Grad, kleinstes
  umschließendes Rechteck).
- **Drehen** nur in ganzen Grad über ein festes Eingabefeld (Enter wendet an).
- **Einstellungen** überarbeitet: Seiten mit Überschrift, Allgemein zuerst,
  Info mit GitHub und Lizenz, eigene Seite Software-Add-ins, einheitliche
  Feldgrößen, Listen mit Knöpfen +, Duplizieren und −, Materialprofile nach
  Dicke gruppiert und nach Verfahren gefärbt, Regeln und Vorlagen in einem
  Bereich; ähnliche Farben (Farbton ±35°) werden in Regeln gleich behandelt.

## 0.19.0 – 16.10.2026

- **Zeichnung größer als die Zeichenfläche** (egui): Ragt eine importierte
  Zeichnung über die Zeichenfläche ihrer Datei hinaus, fragt die App, ob alles
  oder nur die Zeichenfläche übernommen wird. Beim Import mehrerer Dateien,
  auch als zusätzliche Teile, gilt eine Antwort für alle.
- **Windows-Oberfläche**: Das Mausrad zoomt die Arbeitsfläche, solange der
  Zeiger darüber steht. Die farbige Bearbeitungsvorschau wird in der
  angezeigten Größe gerechnet, dünne Linien bleiben sichtbar. Die Titelleiste
  ist hell wie die Oberfläche; Position und Größe passen in die Seitenleiste.
- **Sende-Dialog** (egui und macOS): Der allgemeine Hinweis unter den
  Aufträgen entfällt; Warnungen zum Auftrag bleiben.
- Formatierung und Clippy-Hinweis behoben, damit der Release-Workflow wieder
  durchläuft.

## 0.18.0 – 15.10.2026

- **Kamera wie in VisiCut** (Einstellungen → Lasercutter → Kamera, egui und
  macOS): **Suchen** findet VisiCam-Kameras im lokalen Netz; **Kamera-Benutzer**
  und **Kamera-Passwort** werden als HTTP-Basic-Anmeldung gesendet;
  **Aktualisierung (ms)** holt bei eingeblendetem Kamerabild laufend neue
  Bilder (mindestens 50 ms, nach Fehlern mit wachsendem Abstand).
- **Passwörter geschützt**: unter macOS im Schlüsselbund statt in der
  Geräteliste; Exporte lassen sie immer weg. VisiCut-Geräte bringen Benutzer,
  Passwort und Zeiten beim Import mit.

## 0.17.0 – 15.10.2026

- **Weitere Schnittreihenfolgen aus VisiCut** (Menü **Job →
  Schnittreihenfolge**, egui und macOS): „Wie in der Datei“, „Nächster Pfad“
  und „Kleinste zuerst“, portiert aus LibLaserCut. „Kürzeste Leerfahrten“
  bleibt Standard, „Klassisch“ unverändert byte-gleich mit Java.
- **Anfasser auf der Arbeitsfläche** wie in VisiCut: Ecken und Kantenmitten
  ändern die Größe (Kette hält das Seitenverhältnis, Umschalt kehrt das um),
  der Kreis über dem Motiv dreht es um seine Mitte mit Vorschau und Gradzahl
  (Umschalt: 15°-Schritte, ⌘Z widerruft).
- **Gravurauflösung je Schritt**: 166, 200, 250, 333, 500 oder 1000 DPI wie im
  Windows-Treiber des iLaser 4000 (`ESC D` als Teiler von 4000 DPI, nur für
  Gravurzeilen). Standard bleibt 500 DPI, byte-gleich mit Java; andere
  Auflösungen sind am Gerät noch nicht erprobt und werden mit Hinweis
  gesendet. Gravuren eines Auftrags brauchen dieselbe Auflösung.
- **Nur Umriss** (VisiCut „useOutline“) für Schneid- und Markierschritte:
  geschnitten wird nur der Rand der gemeinsamen Fläche aller Objekte;
  Flächenvereinigung mit `i_overlay` (MIT/Apache-2.0).
- **Als VisiCut-Projekt (PLF) exportieren** (Menü Datei): SVG je Teil in mm,
  Position und Zuordnung (Gesamt, Einzeln über IDs, Regeln, Rest, Ignorieren)
  mit den FAU-Profilnamen, damit Java-VisiCut seine Laserwerte findet.
- **PLF-Import**: übernimmt Gravurauflösungen und „Kontur“ (Nur Umriss);
  Zuordnungen ohne Bedingung gelten jetzt auch für Bilder, DXF und PDF.
- **Oberfläche**: In „Einzeln“ erscheinen nur Verfahren mit zugeordneten
  Objekten, die Objektliste wächst bis fünf Zeilen mit; Tooltips für
  Helligkeit, Invertieren, Bidirektional und Von unten nach oben.

## 0.16.0 – 15.10.2026

- **Kürzeste Leerfahrten ist Standard**: Die Schnittreihenfolge steht im Menü
  **Job** (egui und macOS) ohne „experimentell“; VisiCuts Reihenfolge heißt
  „Klassisch“. Ältere Projekte ohne gespeicherte Reihenfolge öffnen klassisch.
- **Alles in eine Datei** (Schalter in der Auftragsvorschau, bleibt
  gespeichert): ein einziger Auftrag `Job_…` mit allen Verfahren wie in
  Java-VisiCut, Gravuren zuerst; der Jobmodus wird nur bei einem Wechsel
  gesendet. Die Vorschau lädt beim Umschalten nicht mehr sichtbar neu.
- **Klarere Fehlermeldungen**: „Kein Material zum Lasern gewählt“ beim Senden
  und Exportieren; bei 0 % Leistung nennt die Meldung das Verfahren.
- **Arbeitsfläche zeigt die Bearbeitung**: Schnitt- und Markierkonturen in
  ihren Farben, Gravuren so, wie sie graviert werden; „Bearbeitung anzeigen“
  schaltet zurück auf das Original.
- **Hervorheben unter der Maus**: Objekte auf der Arbeitsfläche werden gelb
  umrandet und in der Objektliste markiert (und umgekehrt). Die Auswahl hat
  einen gestrichelten schwarzen Rahmen statt des blauen.
- **Raster und Lineale passen sich dem Zoom an** (Schritte 1–2–5) und nennen
  die Einheit; „Zurücksetzen“ statt „Einpassen“. Mausrad-Zoom funktioniert
  durchgehend (macOS).
- **Nesting**: Gravuren werden nebeneinander gelegt (weniger Gravurzeilen,
  der Laser graviert zeilenweise in X); gemessen wird an der Schnittlinie, bei
  0 mm Abstand schneidet „Doppelte Linien entfernen“ gemeinsame Kanten nur
  einmal. Importierte PDF- und EPS-Zeichnungen bleiben eine Gruppe.
- **PDF-Import** schneidet die Seite auf den sichtbaren Inhalt zu; der
  Seitenrand gilt nicht mehr als Motivrahmen.
- **Regeln**: Die Vorlagen „Alles schneiden/gravieren/…“ entfallen (dafür gibt
  es „Gesamt“); Farbwerte zeigen ein Farbfeld im Menü. Schritte haben ➕
  (Kopie anlegen) und ein umschaltbares Verfahren.
- **Einzeln**: Es erscheinen nur Verfahren, denen Objekte zugeordnet sind;
  die Objektliste wächst bis fünf Zeilen mit und scrollt darüber.
- **Menüs** (macOS): Symbolleiste mit Öffnen, Sichern, Vorschau, Export und
  Senden; **Datei → Lasercutter** wählt das Gerät, **Datei → Einstellungen …**
  (⌘,) verwaltet die Geräte. Der Projektname wird per Doppelklick im Kopf der
  Arbeitsfläche geändert. Rasteroptionen haben erklärende Tooltips.

## 0.15.0 – 14.10.2026

- **Profile folgen dem Lasercutter** (egui und macOS): Die Auswahl „Profile“
  entfällt; Material und Stärke kommen aus den Profilen des gewählten
  Lasercutters. Der Epilog-Zing-Katalog ist entfernt, da nur LTT-Geräte
  eingerichtet werden können.
- **Stärke nur bei Bedarf**: Materialien ohne echte Stärke zeigen keine
  Stärke-Zeile; bis zu drei Stärken erscheinen als eigene Knöpfe, mehr
  (Acryl) weiterhin im Menü.
- **Position und Größe wie in Grafikprogrammen** (egui und macOS):
  Bezugspunkt, X/Y und B/H mit der Einheit im Feld, rechts die Kette für das
  Seitenverhältnis; Drehen und Spiegeln als Symbole, der Winkel gilt mit ⏎
  oder ✓.
- **macOS-Oberfläche**: Das Bezugspunkt-Feld reagiert wieder auf Klicks
  (alle Klickflächen lagen oben links). Lange Material- und Gerätenamen
  werden in einer Zeile mit „…“ gekürzt. Der Kopf der Arbeitsfläche ist nicht
  mehr verblasst und angeschnitten. Das Bett lässt sich nicht mehr über den
  Ursprung oder den Rand hinaus verschieben und zeichnet nicht mehr über
  seinen Bereich hinaus; die Linealzahl 1000 hat Platz.

## 0.14.0 – 14.10.2026

- **Kein „Änderungen sichern?“ mehr** (egui und macOS): Beim Öffnen, bei
  **Neu** und beim Beenden legt die App ungesicherte Stände im Ordner `cache`
  des Einstellungsordners ab (höchstens zehn) und führt sie als
  „Name (ungesichert).vcr“ unter **Zuletzt geöffnet**. Der beim Beenden
  abgelegte Stand öffnet beim nächsten Start wieder. **Sichern** fragt bei
  einem Zwischenstand nach dem Ort und löscht ihn danach.
  **Datei → Zwischenspeicher leeren …** löscht nach Bestätigung alle Stände.
- **Auftragsvorschau zeigt das ganze Arbeitsbett** (1000 × 600 mm, egui und
  macOS) statt eines Ausschnitts um den Auftrag; macOS zeichnet den Bettrand.
- **Startpunkt oben rechts**: Der LTT fährt zur Referenz nach oben rechts.
  Jeder Gerätejob beginnt in Simulation und Zeitschätzung dort (1000, 0 mm);
  „Kürzeste Leerfahrten“ sucht den ersten Pfad ab dieser Position. Die
  gesendeten Daten mit der Reihenfolge „Wie VisiCut“ ändern sich nicht.
- **Verbindung im lokalen Netz unter macOS**: Das App-Bundle erklärt den
  Zugriff aufs lokale Netzwerk (`NSLocalNetworkUsageDescription`), damit macOS
  danach fragt. Verbindungsfehler nennen Adresse und Systemfehler; blockiert
  macOS den Zugriff, verweist die Meldung auf Systemeinstellungen →
  Datenschutz & Sicherheit → Lokales Netzwerk.

## 0.13.0 – 12.10.2026

- **Mehrere Teile** (egui und macOS) wie die PlfParts in VisiCut: Jede
  hinzugefügte Datei ist ein eigenes Teil mit eigener Position, Größe,
  Drehung und Zuordnung (Gesamt, Einzeln, Regeln; PLF-Dateien behalten ihre
  Zuordnung). Teile-Liste in der Seitenleiste, Klick auf ein Teil wählt es,
  **Datei → Hinzufügen …** (Strg/⌘+Umschalt+O), Ablegen mehrerer Dateien,
  **Teil duplizieren** und **Löschen** des gewählten Teils. Beim Senden werden
  alle Teile zusammengeführt, weiterhin ein LTT-Auftrag je Verfahren; die
  Vorschau zeigt alle Teile. Ältere Projekte öffnen unverändert als ein Teil.
- **Nullpunkt unten links** (VisiCut `originBottomLeft`, egui und macOS):
  Geräteoption, wird aus VisiCut-Geräten übernommen; Lineale und die
  Y-Koordinate zählen dann von unten links, der Bezugspunkt steht unten
  links. Nur Anzeige, der Auftrag ändert sich nicht.
- **Zuletzt geöffnet auch unter macOS**: **Ablage → Zuletzt geöffnet** listet
  die zehn zuletzt geöffneten oder gesicherten Dateien.

## 0.12.0 – 12.10.2026

- **Sprachen** (egui und macOS): Oberfläche, Meldungen des Rust-Kerns und der
  Importfilter auf Deutsch, Englisch, Französisch, Italienisch und
  Niederländisch; Auswahl unter **Darstellung → Sprache**, ohne Auswahl gilt
  die Systemsprache. Neu angelegte Standardwerte (Projektname, „Eigenes
  Material“, „Neues Material“, Schildtext, Namen neuer Formen) entstehen in
  der gewählten Sprache. Ein Test stellt sicher, dass jeder Text in jeder
  Sprache mit denselben Platzhaltern übersetzt ist.
- **Zuletzt geöffnet** (egui): **Datei → Zuletzt geöffnet** listet die zehn
  zuletzt geöffneten oder gesicherten Dateien; Sprache und Liste stehen in
  `app-settings.json` im Einstellungsordner.
- **Oberfläche wie unter macOS** (egui): Werkzeugleiste mit Öffnen, Sichern,
  Vorschau, Export und Senden statt Knöpfen am Ende der Seitenleiste;
  Seitenleiste in der Reihenfolge der macOS-App (Projekt, Rotationseinheit,
  Material, Objektzuordnung, Bearbeitung, Position und Größe) als Karten mit
  Bezeichnung links und Feld rechts; segmentierte Zuordnungswahl, farbige
  Verfahrenswahl, ein Abschnitt je Schritt; Vorschauleiste mit Zeitschätzung
  und Legende; Startansicht ohne Motiv wie unter macOS; besser lesbare
  Hinweistexte und Farbtabelle für die Regelvorlage „Farben“.

## 0.11.0 – 11.10.2026

- **Mehrere Dateien per Drag-and-drop hinzufügen** (egui und macOS): Ist schon
  ein Motiv geladen, kommen abgelegte Grafiken in Originalgröße rechts daneben
  (sonst darunter) hinzu, statt das Motiv zu ersetzen. Ohne Motiv öffnet die
  erste Datei, die übrigen werden angehängt. Bestehende Objekte behalten
  Nummern und Zuordnungen; bei Einzelzuordnung nennt ein Hinweis die noch
  nicht zugeordneten neuen Objekte. Gleichnamige IDs und CSS-Klassen (z. B.
  `cls-1` aus Illustrator) werden umbenannt. Widerrufen nimmt das ganze
  Ablegen zurück; nicht lesbare Dateien werden gemeldet.
- **Profile anderer Lasercutter**: Dropdown „Profile“ über dem Material
  wechselt zwischen den FAU-Profilen des LTT iLaser 4000 und des Epilog Zing
  (42 Materialien, 128 Profile, nur lesbar, mit Hinweis zur Prüfung am LTT).

## 0.10.0 – 11.10.2026

- **Absturz behoben** beim Wechsel zwischen Gesamt, Einzeln und Regeln
  (macOS): entfernte Schritte und Bedingungen werden nicht mehr über einen
  veralteten Index gelesen.
- **Nesting** funktioniert mit Kopien im Raster (z. B. 5 × 5 Kopien, 1 mm
  Abstand): Teile werden nach ihren sichtbaren Umrissen angeordnet, und jedes
  Teil wird nur einmal eingebettet statt mit dem ganzen Dokument.
- **Materialprofil ist der Standard**: Es wird bei Material, Stärke und
  Verfahren automatisch übernommen. Abweichende Werte sind orange markiert
  und lassen sich links vom Feld zurücksetzen.
- **Regeln** erklärt; neue erste Vorlage „Rot schneiden, Blau gravieren, Grün
  markieren“ (#ff0000, #0000ff, #00ff00).
- **Bezugspunkt** als Rahmen mit acht verbundenen Quadraten und freiem
  Mittelpunkt.
- **Arbeitsbett**: rote Warnung über dem Bett, wenn das Motiv nicht passt;
  Rasterschalter auch auf macOS; Zoom mit Mausrad und Trackpad um den
  Mauszeiger, Verschieben mit zwei Fingern.
- Dropdowns rechtsbündig mit sichtbarem Menüpfeil; „Drehachse“ heißt jetzt
  „Rotationseinheit“; „Auf dem Arbeitsbett zentrieren“ und die Hinweise am
  Ende der Seitenleiste entfallen.

## 0.9.0 – 11.10.2026

- **Transformieren** wie in Grafikprogrammen: Bezugspunkt (3 × 3) für X/Y
  und Größenänderungen, Drehen um einen beliebigen Winkel, 90°-Schritte,
  horizontal und vertikal spiegeln (ohne Verzerren).
- **Rechtsklick auf das Motiv**: Duplizieren, Kopien im Raster, Nesting,
  Drehen, Spiegeln, Zentrieren und Löschen.
- **Löschen**: Entf/⌫ (macOS auch ⌘⌫) entfernt das Motiv, „Objekt löschen“
  im Kontextmenü der Objektliste ein einzelnes Objekt; Zuordnungen rücken
  nach.
- **Widerrufen** (⌘Z/Strg+Z) für Löschen, Drehen, Spiegeln, Duplizieren und
  die Objekt-Werkzeuge (ein Schritt).
- **Duplizieren** (⌘D/Strg+D) legt eine Kopie rechts daneben oder darunter.
- macOS: Der Inspektor scrollt nicht mehr unter die Fensterknöpfe.

## 0.8.0 – 11.10.2026

- **Text und Formen ohne Inkscape** (Menü „Objekt“): Text mit den Schriften
  der App (fett, kursiv, mehrzeilig, Ausrichtung), Rechteck mit Eckenradius,
  Ellipse, Vieleck und Stern, je zum Gravieren, Schneiden oder Markieren.
  Text wird in Umrisse umgewandelt und daher überall gleich geschnitten.
- **Schild-Assistent**: Platte mit Eckenradius, 0/2/4 Befestigungslöchern,
  optionalem markiertem Rahmen und zentriertem Text in einem Schritt.
- **Kopien im Raster**: Spalten, Zeilen und Abstände; Zuordnungen gelten für
  alle Kopien.
- **Einfaches Nesting**: Teile (Objekte der obersten Ebene bzw. einer
  Inkscape-Ebene) in gewünschter Anzahl nach Umrissrechtecken auf eine
  Fläche verteilt, größte zuerst, optional um 90° gedreht; nicht passende
  Teile werden gemeldet.
- Das bestehende Motiv bleibt dabei unverändert eingebettet; Objektnummern,
  Einzelzuordnungen und Regeln bleiben gültig. Neue Schritte erhalten das
  Materialprofil.
- Releases: Jede neue Version auf `master` wird als vollständiges Release
  (nicht als Vorabversion) mit diesem Abschnitt veröffentlicht. Die
  macOS-App kann mit einer Developer ID signiert und notarisiert werden,
  sobald die Zertifikats-Secrets hinterlegt sind.

## 0.7.0 – 11.10.2026

- Maschinenwerte je Lasercutter: Zeilenversatz-Tabelle, Kurvenbeschleunigung
  und Verweilzeit am Konturstart; Import aus VisiCut-Gerätedateien.
- Zeilenversatz-Testmuster mit Übernahme des besten Blocks in die Tabelle.
- Experimentelle Kurvenplanung mit der Firmware-Rampe 0,1 g.
- Genauere Zeitschätzung (Verweilzeit je Kontur, Gravurfaktor 6).
- Firmware-Analyse des iLaser 4000 in PROTOCOL.md.

## 0.6.0 – 11.10.2026

- Gleicher Funktionsumfang in der macOS- und der Windows/Linux-Oberfläche:
  Menüleiste, Vorschau mit Zeitslider, Materialbibliothek, Einzel- und
  Regelzuordnung mit Wertvorschlägen.
- Option „Doppelte Linien entfernen“.

## 0.5.0 – 10.10.2026

- Funktionsgleichheit mit VisiCut Java: Bitmap-Vektorisierung,
  PLF-Zuordnungen, Clipping, Schnittreihenfolge „innen zuerst“,
  eingebauter EPS-Interpreter.
- Byte-genauer Vergleich mit LibLaserCut in 14 Testfällen.
- Experimentelle Schnittreihenfolge „Kürzeste Leerfahrten“.
