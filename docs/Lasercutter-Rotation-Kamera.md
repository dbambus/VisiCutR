# Lasercutter, Rotationseinheit und Kamera

**Datei → Lasercutter** wählt den aktiven Lasercutter, **Datei →
Einstellungen …** (⌘E bzw. Strg+E) verwaltet
mehrere LTT iLaser 4000:
Name, Hostname, Port, Rotationseinheit, Kamera-URL, Kamerakalibrierung,
Nullpunkt unten links und den Hinweis nach dem Senden. Andere
Lasercutter-Typen werden nicht unterstützt. **Nullpunkt unten links** (VisiCut
`originBottomLeft`) lässt Lineale und die Y-Koordinate von unten links zählen
und setzt den Bezugspunkt nach unten links; der Auftrag ändert sich nicht.
Beim ersten Start ist das FAU-Gerät aus den VisiCut-Einstellungen eingerichtet.
Die Auswahl im Inspektor bestimmt Ziel und verfügbare Funktionen.

- **Importieren** liest VisiCut-Gerätedateien (`devices/*.xml`),
  `.vcsettings`-Archive und eigene Exporte (`.vcrdevices`). **Herunterladen**
  ruft die FabLab-Einstellungen eines FabLabs aus VisiCuts Liste von dessen
  Einstellungs-Server ab; ein Dialog fragt, was übernommen wird: die LTT-iLaser-4000-Geräte (ersetzen gleichnamige), die
  Materialien mit ihren Laserwerten (ersetzen die Materialbibliothek; ein
  Laserprofil mit mehreren Einträgen wird zu Durchgängen und weiteren
  Parametersätzen, die ein Schritt mit diesem Material übernimmt) und
  die Zuordnungen als Vorlagen. Wie in Java-VisiCut prüft VisiCutR danach auf
  Wunsch einmal am Tag beim Start, ob das FabLab eine neue Fassung
  veröffentlicht hat, und bietet sie zum Übernehmen an. **Exportieren**
  schreibt alle Geräte als JSON.
- Die Geräteliste liegt unter `~/Library/Application Support/VisiCutR`
  (Windows `%APPDATA%\VisiCutR`, Linux `~/.config/visicutr`);
  `VISICUTR_CONFIG_DIR` setzt einen anderen Ordner.
- **Maschine**: Zeilenversatz-Tabelle für die bidirektionale Gravur
  (10 … 100 %, 1/4000 Zoll), Kurvenbeschleunigung (LibLaserCut 2000 mm/s²
  oder experimentell „Firmware 0,1 g“) und Verweilzeit am Konturstart für die
  Zeitschätzung. VisiCut-Gerätedateien liefern Tabelle und Beschleunigung mit.
- **Zeilenversatz kalibrieren**: Testmuster öffnen und gravieren, je
  Geschwindigkeit den Block mit den geradesten Kanten wählen und in die
  Tabelle übernehmen (siehe [LTT-Protokoll](LTT-Protokoll.md)).
- **Rotationseinheit**: Bei Geräten mit Rotationseinheit lässt sie sich je Projekt mit
  Werkstückdurchmesser einschalten (siehe [LTT-Protokoll](LTT-Protokoll.md)).
- **Autofokus, Druckluft, Absaugung** steuert der LTT-Treiber nicht – auch
  nicht im Java-Original. Der Gerätehinweis erinnert nach dem Senden daran.
  Für die Druckluft ist der Ausgang (Pin) am Gerät unbekannt; sie wird nicht
  weiter verfolgt.
- **Kamera** (⌘K): Das Foto der Kamera-URL wird über die Homographie der
  Kalibrierung entzerrt und unter das Arbeitsbett gelegt (⇧⌘K aktualisiert).
  Eingeblendet erscheint es auch im Reiter „Vorschau“ unter der Simulation;
  der Schalter **Kamerabild anzeigen** und ⟳ stehen dort ebenfalls.
  Das FAU-Kamerabild ist nur im FAU-Netz erreichbar.
- **Reststücke erkennen …** (neben **Kamera**) zeigt die Umrisse von
  Materialresten im Kamerabild. **Motive platzieren** legt alle geladenen
  Motive darauf, ohne über Kanten oder Löcher zu ragen. Durchgerechnet werden
  alle Ecken und viele Reihenfolgen, die besten werden weiter verbessert. Es
  gewinnt die Anordnung, bei der am meisten passt, dann die mit großem freiem
  Rechteck und wenig Verschnitt zwischen den Teilen.
  - **Reststück**: „Automatisch“ nimmt das kleinste, auf das alles passt,
    sonst mehrere. Ein bestimmtes wählt man in der Liste oder bei offenem
    Fenster per Klick auf dem Bett (noch ein Klick hebt die Wahl auf).
    Bei mehreren Dateien hat jede ihr eigenes Ziel; der Klick gilt für das
    gewählte Motiv. „Nicht verschieben“ lässt eine Datei liegen, die
    übrigen werden um sie herum platziert.
  - **Abstand** gilt zwischen den Teilen, zur Materialkante der
    **Sicherheitsabstand** der Erkennung.
  - **Drehen**: „An Kanten ausrichten“ (Vorgabe) legt die Teile parallel zu den
    Kanten, auch bei schräg liegenden Reststücken (ganze Grad). „Keine
    Drehung“ erhält etwa die Richtung der Holzmaserung.
  - **Jede Datei als Ganzes platzieren**: Aus werden ringsum ausgeschnittene
    Teile einzeln gelegt, Gravuren und Löcher darin bleiben bei ihrem Teil,
    auch noch nicht zugeordnete. Liegt eine Gruppe über mehreren Teilen,
    bleiben diese zusammen, ebenso reine Gravuren. Vorgabe: an bei mehreren Dateien, aus
    bei einer.
  - Was nicht passt, liegt danach rechts neben dem Bett. Widerrufen (⌘Z)
    stellt die vorige Lage wieder her.
- **Kamera-Einstellungen** (Einstellungen → Lasercutter → Kamera, aufgebaut
  wie VisiCuts Dialog): **Suchen** neben der Kamera-URL findet VisiCam-Kameras
  im lokalen Netz (UDP-Rundsendung „VisiCamDiscover“ an Port 8888, drei
  Sekunden); gefundene Kameras stehen zur Wahl und werden erst per Klick
  übernommen, die Anmeldung nur, wenn die neue Adresse auf denselben Rechner
  zeigt. Kamera-Adressen sind nur über http(s) erlaubt. Benutzer und
  Passwort gehen als HTTP-Basic-Anmeldung mit, nur wenn beides gesetzt ist.
  Das Passwort liegt in der Geräteliste (`devices.json`), die unter macOS und
  Linux nur der eigene Benutzer lesen darf (Rechte 0600), unter Windows im
  privaten Profilordner; Exporte lassen es immer weg. **Automatisch
  aktualisieren** (VisiCut „Zeiten (ms) Kamera“) holt bei eingeblendetem Bild
  nach jeder Pause (mindestens 50 ms) ein neues; ausgeschaltet lädt es nur
  beim Einblenden und mit ⟳ bzw. ⇧⌘K. Nach Fehlern geht es mit wachsendem
  Abstand ab 10 s weiter. Neue Geräte, auch aus VisiCut mit Zeiten 0
  (dort 50 ms), aktualisieren alle 1000 ms; bereits eingerichtete behalten
  ihre Einstellung.
- **Stream**: Liefert die Kamera-URL einen MJPEG-Stream (bei mjpg-streamer
  `?action=stream` statt `?action=snapshot`), läuft das Bild von selbst.
  VisiCutR entzerrt immer nur das neueste Bild, höchstens 10 je Sekunde. Die
  Kalibrierung gilt weiter, wenn der Stream dieselbe Bildgröße hat wie das
  Kalibrierfoto. Läuft das Bild von selbst (Stream oder automatische
  Aktualisierung), entfällt ⟳.
- **Kalibrieren**: Im Kalibrierdialog die Kalibrierseite als Projekt öffnen
  und auf Restmaterial markieren (je Marker ein 10-mm-Kreuz mit
  Zählstrichen wie in VisiCut). Danach ein Foto aufnehmen, die nummerierten
  Marker auf die Kreuze ziehen und übernehmen. Mindestens vier Punkte, nicht
  auf einer Linie. Neue Kalibrierungen nutzen ein Raster aus 5 × 3 Kreuzen
  bis 20 mm an den Rand des Betts, damit fast die ganze Laserfläche zwischen
  Kreuzen liegt. Ältere Kalibrierungen mit 50 mm Rand behalten ihre Punkte;
  „5 × 3 Kreuze“ unter Anordnung setzt das neue Raster. Liegt ein Kreuz
  außerhalb des Kamerabilds, wird es mit „−“ entfernt.
  „Kreuze erkennen“ setzt die Punkte auf die Kreuzmitten; mit vorhandener
  Kalibrierung oder mindestens drei erkannten Passmarken geschieht das nach
  dem Foto automatisch. Im Foto lässt sich
  zoomen (Zwei-Finger-Zoom, ⌘/Strg + Mausrad) und mit den Pfeiltasten
  feinjustieren.
- **Objektiv**: Ab 6 Kreuzen bestimmt die Kalibrierung die radiale
  Verzeichnung (k1, ab 10 Kreuzen auch k2). Das Profil „Raspberry Pi Camera
  v3“ (IMX708, 4,74 mm, 4608 × 2592 px; die FAU-Kamera) liefert Bildmitte und
  Brennweite, die Verzeichnung kommt ganz aus den Kreuzen.
- **Bildgröße**: Die Kalibrierung merkt sich die Größe des Kamerabilds.
  Liefert die Kamera eine andere (z. B. nach einem Kamerawechsel), wird das
  Bild nicht untergelegt, sondern ein Hinweis zum Neukalibrieren gezeigt; der
  Kalibrierdialog setzt die Kreuze dann neu.
- **Genauigkeit**: Neben „Kalibrierung“ steht ab 5 Punkten der größte
  Restfehler der Kalibrierkreuze in mm. Zwischen den Kreuzen kann der Fehler
  größer sein.
- **Passmarken**: Runde Zielscheiben-Aufkleber (Ring mit Punkt) am Rahmen
  werden beim Kalibrieren erkannt und gespeichert. Spätere Kamerabilder
  werden daran nachgeführt, wenn sich die Kamera z. B. mit dem Deckel bewegt.
  Ihre Lage auf dem Bett bleibt auch ohne Kalibrierung beim Gerät
  (`camera_markers`): Nach einem Kamerawechsel sagt sie im Kalibrierdialog
  voraus, wo die Kreuze im neuen Bild liegen.
- **Kameraserver**: `visicutr-cameraserver` ersetzt Java-VisiCuts `tools/cameraserver` und
  beantwortet jede HTTP-Anfrage mit einem frischen Foto eines
  Aufnahmebefehls, z. B.
  `visicutr-cameraserver -- gphoto2 --capture-image-and-download --stdout` oder
  `visicutr-cameraserver --output snap.jpg -- imagesnap -q snap.jpg`
  (`--port`, `--rotate 90`). Er liegt in `VisiCutR.app/Contents/MacOS`
  bzw. neben der Windows-/Linux-Programmdatei. Ohne Anmeldung lauscht er nur
  auf diesem Rechner (127.0.0.1); `--bind ADRESSE` wählt eine andere
  Adresse, `--bind 0.0.0.0` öffnet ihn ohne Anmeldung fürs ganze Netz. Mit
  `--user NAME` und einem Kennwort verlangt er eine Anmeldung und lauscht im
  ganzen Netz; VisiCutR sendet dafür Kamera-Benutzer und -Kennwort des
  Geräts. Das Kennwort steht am besten in einer Datei (`--password-file
  DATEI`) oder in der Umgebungsvariable `VISICUTR_CAMERA_PASSWORD`;
  `--password` zeigt es in der Prozessliste. Die Anmeldung geht unverschlüsselt
  über HTTP, also nur im Labornetz verwenden. Ohne Anmeldung beantwortet der
  Server nur Anfragen an eine IP-Adresse oder an `localhost`; steht in
  VisiCutR ein Rechnername in der Kamera-URL, wird er mit
  `--allow-host NAME` freigegeben. So kann keine Website das Kamerabild
  über DNS-Rebinding lesen. Jede
  Verbindung hat Fristen (Anfrage 10 s, Antwort 30 s), der Aufnahmebefehl
  wird nach 30 s beendet, Fehlerdetails stehen nur in der Konsole des
  Servers.
<!-- Abgeschaltet: Auf der FAU-Laserkamera erhöhte die Objektivkalibrierung
     aus calibration.npz nur den Fehler (≈ 0,3 mm → ≈ 1,1 mm); die Kreuze der
     Kamerakalibrierung bestimmen die Verzeichnung genauer.
- **Objektivkalibrierung mit Schachbrett**: `visicutr-lenscal` ersetzt
  [undistort-webcam](https://github.com/fau-fablab/undistort-webcam) ohne
  Docker und OpenCV. Es liegt neben `visicutr-cameraserver`. Die Kamera-URL
  kommt aus den Geräten von VisiCutR oder wird eingetragen; „Foto
  aufnehmen“ holt ein Bild, „Fotos laden …“ (oder Dateien beim Start als
  Argumente) nimmt vorhandene. Das Schachbrett (10 × 7 Felder, 9 × 6 innere
  Ecken, `chessboard.jpg` aus undistort-webcam) wird in jedem Foto erkannt;
  blaue Punkte zeigen, welche Bildbereiche die anderen Fotos abdecken. 10
  bis 20 Fotos, das Brett auch in den Bildecken und geneigt: flach liegende
  Bretter legen die Brennweite kaum fest. „Kalibrieren“ rechnet wie
  OpenCV `calibrateCamera` (fx, fy, cx, cy, k1, k2, p1, p2, k3) und zeigt
  den Restfehler je Foto; „calibration.npz speichern …“ schreibt die Datei
  im Format von undistort-webcam. Auf dessen Testfotos weicht die
  Entzerrung im Schachbrettbereich im Mittel 0,04 px von OpenCV ab.
-->

[← Übersicht](README.md)
