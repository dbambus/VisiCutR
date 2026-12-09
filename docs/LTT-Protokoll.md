# LTT iLaser 4000: Portierungsstand

Der Rust-Treiber basiert auf `LaserToolsTechnicsCutter.java` aus
LibLaserCut (Autor Maximilian Gaukler, mit Teilen von Thomas Oster,
LGPL-3.0-or-later). Die Originalquelle und das FAU-Geräteprofil stehen
im Ordner `reference`. Abruf: 8. Oktober 2026.

Originalquellen:

- https://github.com/t-oster/LibLaserCut/blob/master/src/main/java/de/thomas_oster/liblasercut/drivers/LaserToolsTechnicsCutter.java
- https://github.com/fau-fablab/visicut-settings/blob/master/devices/LTT_32_iLaser_32_4000.xml

Übernommen wurden Initialisierung, Dateiname mit VC-Präfix, XY-Modus,
Bounding-Box-Struktur, Prescaling 8 (4000/500 DPI), Materialradius,
Kompressionskonstante C0, Graustufenpalette, Vektormodus,
Leistungs- und Geschwindigkeitsbefehle, PPI-Teiler, PA/PR/PD/PU,
Rasterzeilen, abschließendes BYE, additive 16-Bit-Prüfsumme und
32-Bit-Dateilänge. Zahlen sind Big Endian. Der normale Y-Ursprung
wird für Bewegungen vom oberen zum unteren linken Rand umgerechnet.
Bounding-Box-Werte folgen der separaten Längen-Konvertierung des
Java-Treibers und werden dort nicht gespiegelt.

Gravurauflösung (neu gegenüber Java, dessen LTT-Treiber fest 500 DPI
sendet): `ESC D` im Kopf ist ein Teiler der 4000-DPI-Maschinenauflösung und
gilt nur für Rasterzeilen; Vektoren bleiben bei 500 DPI. Wählbar sind die
Werte des Windows-Treibers iLASER-4000 6.4 (`ResoList`): 166, 200, 250, 333,
500 und 1000 DPI, also Teiler 24, 20, 16, 12, 8 und 4; mehr als 1000 DPI ist
für Gravuren nicht zulässig. Die Rasterzeilen werden mit 4000 / Teiler DPI
gerendert, ihre Start-X/Y in Maschinenschritten (Pixel × Teiler) gesendet;
Zeilenabstand, Overscan, Zeilenversatz und Zeitschätzung rechnen in derselben
Auflösung. Teiler und Bitmuster der Zeilen müssen zusammenpassen, sonst fährt
der Kopf falsch. Weil es nur ein `ESC D` je Datei gibt, lehnt die App
Aufträge mit Gravuren unterschiedlicher Auflösung ab. Bei 500 DPI sind die
Bytes unverändert (Java-Vergleich). Andere Auflösungen sind am Gerät noch
nicht erprobt; die App weist darauf hin.

Das veröffentlichte FAU-Profil verwendet `lasercutter2:9100`,
1000 × 600 mm, 4000 Maschinen-DPI, 500 Job-DPI und 338,677 mm/s
nominale Schnittgeschwindigkeit. Für die Zeitschätzung ist Gravieren 6-mal so
schnell wie Schneiden (`vspeedfactor` des Geräts; Java schätzt 6,4). Die
Raster-Verschiebetabelle des FAU-Geräts ist
[-2, -4, -7, -10, -13, -15, -17, -19, -21, -23] (je Gerät einstellbar).

Seit Version 0.2.1 ist die eingestellte Geschwindigkeit ein Prozentwert
von 0,1 bis 100 %, wie im ursprünglichen LTT-Treiber und in den FAU-Profilen.
Der ESC-S-Befehl erhält diesen Wert in Zehntelprozent: 9 % wird zu 90,
100 % zu 1000. Die zuvor verwendete Umrechnung in mm/s ist ausschließlich
für die Migration von Projektformat 1 erhalten. Neue Projekte speichern
`speed_percent` in Formatversion 2; die Migration berücksichtigt Schnitt
und Gravur getrennt, damit bestehende Einstellungen erhalten bleiben.

Die Rust-App schickt Jobs ohne Autorun über eine TCP-Verbindung, deren
Schreibseite anschließend geschlossen wird. Das Protokoll enthält hier
keine Gerätequittung; erfolgreiche TCP-Übertragung bestätigt keine
erfolgreiche Verarbeitung auf dem Lasercutter. Es gibt keine automatische
Wiederholung nach Fehlern.

## Bewusste Einschränkungen

- Kurven werden wie Java2Ds `FlatteningPathIterator` in Geraden zerlegt: in
  500-DPI-Pixeln mit der Flachheit 0,2 px (`getRequiredCurvePrecision` bei
  Tangentialkurven), höchstens zehn Halbierungen. Wie VisiCuts
  `ShapeConverter` entfallen Linienenden, deren abgeschnittenes Pixel dem des
  letzten Punkts gleicht; die Schließlinie bleibt immer. Konturpunkte sind
  `f64` wie in Java: Die Transformationen vom SVG-Nutzerraum nach mm
  (viewBox-Maßstab aus Breite/Höhe in mm, Gruppen- und Elementtransformationen)
  werden in `f64` angewandt, nicht mit den `f32`-Matrizen von usvg/tiny-skia,
  deren Rundung einzelne Punkte über 500-DPI-Pixelgrenzen schob. Folgt auf `Z`
  ein Zeichenbefehl ohne `M`, läuft die Kontur wie in Java2D ohne Abheben vom
  Startpunkt weiter. Konturen mit `stroke-width` 0 (Haarlinien mancher
  CAD-Exporte) werden wie in VisiCut geschnitten. Die Dokumentgröße folgt
  VisiCuts `determineResolution`: absolute Einheiten mit viewBox sind exakt,
  Nutzereinheiten (px, einheitenlos, fehlende oder Prozentgröße, keine
  viewBox) zählen mit 90 DPI, ab Inkscape 0.92 mit 96 DPI, bei
  Illustrator-Exporten mit 72 DPI. Der Gerätename wird wie in Java je
  UTF-16-Einheit gekürzt. Die Pfade werden wie im Java-Treiber (`curveOrLine`) an
  Ecken geteilt. Flache Abschnitte gehen
  als verbundene Tangentialkurve (`PJ … PE <Tempo> PR … PF`) mit
  Geschwindigkeitsplanung bis 2000 mm/s² hinaus (`curve`,
  `curveWithKnownSpeed`, Neuinterpolation 0,9 mm, zehn Aufwärmrunden).
  Die Grenze ist je Gerät einstellbar (`curve_acceleration_mm_s2`, auch aus
  `tangentCurveMaxAcceleration` importiert); „Firmware 0,1 g“ (981 mm/s²)
  plant so sanft, wie der Controller verbundene Kurven selbst rampt. Werte
  ungleich 2000 sind experimentell und erzeugen einen Hinweis; sie gelten
  auch für die Geschwindigkeitsgrenze der Kreisbefehle.
  Geschlossene Kreise bis 101 mm Radius nutzen den Kreisbefehl
  (`PJ PB 0 0 <Mitte> PF`) mit begrenzter Geschwindigkeit und
  proportional reduzierter Leistung; größere Kreise und Drehachsen-Jobs
  verwenden normale Kurven. Arc compensation am Gerät wird wie im FAU-Profil
  als eingeschaltet angenommen. Die Zeitschätzung berücksichtigt Beschleunigung
  und Bremsen (`cuttingTimeForPxDistance`).
  Gestrichelte Konturen (`stroke-dasharray`, `stroke-dashoffset`) werden wie
  in VisiCut (`DashedShape`) als einzelne Striche geschnitten, etwa für
  Perforationen. Strichlängen gelten im Koordinatensystem des Pfads und
  skalieren mit Transformationen und viewBox; das Muster beginnt in jedem
  Teilpfad neu und läuft bei geschlossenen Formen über den Startpunkt
  hinweg. Reine Füllformen bleiben durchgehend.
- Schnittreihenfolge wie VisiCuts Standard „innen zuerst“: wörtliche
  Portierung von `VectorOptimizer`, `OptimizerUtils.joinContiguousLoopElements`
  und `InnerFirstVectorOptimizer` in 500-DPI-Pixeln. Wie in VisiCuts
  `VectorProfile` werden die Formen einmal je `LaserProperty` hinzugefügt;
  jeder Durchgang ist eine weitere gleiche Eigenschaft. Elemente gleicher
  Werte (Leistung, Geschwindigkeit, Fokus = Materialstärke wie VisiCuts
  `useThicknessAsFocusOffset`) bilden eine Gruppe; die Gruppen folgen der
  Reihenfolge von Javas `HashMap` (Bucket des `LaosCutterProperty`-Hashs,
  `computeIfAbsent` fügt neue Schlüssel am Bucket-Anfang ein). Je Gruppe
  kommen erst die geschlossenen Pfade, dann offene Pfade, die verbunden
  werden, wo genau ein anderes Ende innerhalb von 0,9 px (Manhattan-Abstand)
  liegt, auch über Durchgänge hinweg (eine doppelt geschnittene Linie wird
  Hin- und Rückweg). Danach folgt die stabile Sortierung nach
  Begrenzungsrahmen: unterer Rand aufsteigend, rechter aufsteigend, oberer
  absteigend, linker absteigend (Java sortiert viermal stabil, der letzte
  Lauf hat Vorrang). Löcher kommen so vor dem Außenumriss, und
  die Durchgänge einer Kontur folgen direkt aufeinander. Gleiche Rahmen werden
  nicht unterschieden. Ein Teil wird mit einem Encoder erzeugt; Leistung und
  Geschwindigkeit gehen wie im Treiber nur bei Änderung hinaus.
  Nicht nachgebildet: Baum-Buckets der `HashMap` ab acht gleichen Buckets.
- Weitere Reihenfolgen wie VisiCuts `OrderStrategy` (Menü Job, gilt für das
  ganze Projekt): „Wie in der Datei“ (`FILE`) lässt die Pfade unsortiert;
  „Nächster Pfad“ (`NEAREST`) verbindet offene Pfade wie oben und geht vom
  ersten Pfad aus gierig zum nächsten Start- oder (bei offenen Pfaden)
  Endpunkt, euklidisch und ohne Vorrang für innere Konturen; „Kleinste
  zuerst“ (`SMALLEST_FIRST`) sortiert stabil nach der Fläche des
  Begrenzungsrahmens, ohne Pfade zu verbinden. Wörtliche Portierungen von
  `FileVectorOptimizer`, `NearestVectorOptimizer` und
  `SmallestFirstVectorOptimizer`; Java-Referenzbytes gibt es dafür nicht.
- Doppelte Linien entfernen (Option, Standard an, auch für Projekte ohne
  das Feld; ausgeschaltet bleibt die Ausgabe byte-gleich mit VisiCut): Je Schritt werden die Konturen in
  Reihenfolge der SVG geprüft. Teile eines Segments, die ein früheres Segment
  kollinear überdeckt (alle Endpunkte innerhalb 0,02 mm der anderen Geraden,
  auch gegenläufig), entfallen; Reste unter 0,04 mm ebenso. Die übrigen Teile
  werden wieder zu Polylinien verbunden, geschlossene Konturen über ihren
  Startpunkt hinweg. Konturen ohne Überdeckung behalten ihre Punkte exakt.
  Durchgänge und weitere Parametersätze wiederholen weiterhin alles. Gekrümmte
  Linien gelten nur als doppelt, wenn ihre zerlegten Geraden übereinanderliegen.
- Zuordnung wie VisiCuts Mappings: Schritte wählen Objekte einzeln, über
  Bedingungen (Farbe, Linien-/Füllfarbe, Linienstärke in mm mit „=“ oder „≤“,
  Gruppe/Inkscape-Ebene, Typ, ID; jeweils auch negiert) oder als Rest.
  Ignorierregeln nehmen Objekte aus dem Rest. Ein Objekt kann mehrere
  Schritte durchlaufen. Vorlagen enthalten die beiden FAU-Mappings.
  Jeder Schritt kann weitere Parametersätze haben, die nacheinander dieselben
  Objekte bearbeiten. Pro Verfahren entsteht ein eigenständig gerahmter
  LTT-Job mit allen Schritten dieses Verfahrens, in der Reihenfolge
  Engrav → Eng3D → Mark → Cut, mit jeweils eigener TCP-Verbindung. Nach
  jedem Job, auf den noch einer folgt, wird gelesen, bis das Gerät die
  Verbindung schließt (höchstens 30 s), und der nächste Job erst 2 s danach
  verbunden. Ohne das kam die zweite Verbindung, während das Gerät noch den
  ersten Job las; es meldete „Bad length“ und legte den zweiten nicht an.
  Wahlweise („Alles in eine Datei“) enthält ein Job `Job_…` alle Verfahren
  wie in Java (`sortiert Vektorteile ans Ende`): Rasterteile zuerst; der
  Jobmodus (`ESC M`, 1 oder 8 Bit je Pixel) wird wie Javas `setJobMode` nur
  bei einem Wechsel gesendet, die Bounding Box umfasst alle Teile und der
  Overscan ist der größte aller Gravuren.
  Text wird beim Schneiden und Markieren als Glyphenumriss bearbeitet
  (Systemschriften, Ersatz Ubuntu Light/Hack aus egui); fehlt für ein
  Zeichen jede Schrift, wird der Auftrag abgewiesen. Rasterbilder werden beim
  Schneiden abgewiesen, weil Raster beim Schneiden nicht definiert ist.
  Clip-Pfade (`clipPath`) schneiden die Konturen als Schnittmenge mit der
  Vereinigung der Clip-Formen; jede Form zählt nach ihrer Füllregel (`clip-rule`).
  Offene Konturen werden an den Clip-Kanten geteilt und nur innen geschnitten;
  geschlossene Konturen, die ganz innen liegen, bleiben unverändert, und Teile,
  die am Startpunkt zusammenhängen, werden wieder verbunden. Die Schnittpunkte
  liegen auf Segmenten, nicht auf Eckpunkten; Teilstücke werden per Mittelpunkt-
  test innen oder außen zugeordnet. Parallel verlaufende Clip-Kanten und Konturen
  erzeugen keine Schnittpunkte; dort entscheidet allein der Mittelpunkttest. Ein Pfad
  vollständig außerhalb liefert nichts. Ein leerer Clip, ein fehlender Ziel-
  verweis oder ein Ziel, das kein Clip-Pfad ist, werden mit Meldung abgewiesen,
  ebenso verschachtelte Clips. Die Grenze liegt bei 10⁸ Segment-Kanten-Prüfungen
  je Kontur; darüber wird mit Hinweis abgebrochen. Masken und Filter werden
  beim Schneiden abgewiesen, mit Meldung zum Grund: Masken legen nur Transparenz
  fest, Filter verändern nur ein Pixelbild, beides ergibt keine Schnittlinie.
  Text und Rasterbilder innerhalb eines Clip-Pfads werden abgewiesen. Am Gerät
  wurde das Clipping nicht geprüft.
- Gravur mit den LibLaserCut-Rasterverfahren Floyd-Steinberg, Mittelwert,
  Zufall, Geordnet, Raster, Halbton und Halbton aufgehellt (FAU-Standard) sowie
  dem früheren Schwellwert 128 (ältere Projekte). Graustufen nach
  BufferedImageAdapter (0,3 R + 0,59 G + 0,11 B), Helligkeitsverschiebung und
  Invertierung wie im Rasterprofil. Bidirektional (`ESC 1`, Zeile gespiegelt)
  und von unten nach oben wie `LaosEngraveProperty`. Die Zeilenverschiebung
  folgt `getEngraveShiftPixels` einschließlich +0,5 Pixel, mit der Tabelle
  des Geräts (`engrave_shift`, 1/4000 Zoll für 10 … 100 %, Standard und
  Import aus `engraveShiftList` des FAU-Geräts). Jede Zeile wird um die
  abgeschnittenen ganzen Pixel gegen ihre Fahrtrichtung verschoben; Werte
  über +4 verschieben (anders als Java, das dort nichts verschiebt) in
  Fahrtrichtung. Schritte können zusätzlich `engrave_shift_px` haben
  (nur das Zeilenversatz-Testmuster setzt das).
  Wie VisiCuts `RasterProfile` wird nur die Bounding Box der Objekte
  (mit halber Strichbreite) gerastert, `Helper.toRect` schneidet x, y, Breite
  und Höhe einzeln ab; Rasterursprung ist deren Ecke. Gravur ohne, 3D-Gravur
  mit Antialiasing, Bilder mit Nächster-Nachbar-Interpolation. Jeder Durchgang
  ist ein eigener Rasterteil mit Farbcode, Einstellungen bei Änderung und
  Beginn nach rechts.
  Abweichungen: Die geordnete Matrix nutzt 255 statt 256, damit reines Weiß
  nicht gepunktet wird (LibLaserCut macht das seit „Ordered dithering: keep
  pure white white“ ebenso, die Ausgabe ist byte-gleich); „Zufall“ ist
  reproduzierbar statt ungeseedet. Kanten,
  die nicht auf ganzen Pixeln liegen, rastern Java2D und tiny-skia
  unterschiedlich (Pixelmitte bzw. Teilabdeckung); einzelne Randpixel können
  daher abweichen.
- 3D-Gravur: eigener Auftrag, Job-Modus 8 Bit je Pixel (`ESC M 0x02`),
  Leistung je Pixel = Dunkelheit (wie der Java-Treiber nach `invertBits`).
  Abweichungen: Leere Ränder werden bei Leistung 0 (weiß) statt bei Grauwert 0
  abgeschnitten, und die Zeilenverschiebung erfolgt in ganzen Pixeln, damit
  Leistungswerte nicht zwischen Pixeln verschoben werden. Am Gerät nicht
  validiert.
- Motiv größer als der Bauraum (eigene Erweiterung, nicht im Java-Treiber):
  Ragt die Zeichnung über das Bett hinaus, fragen Senden, Export und
  Vorschau nach. Nach „Akzeptieren und abschneiden“ werden Vektorpfade am
  Bettrand gekappt und Gravuren auf das Bett beschnitten, abzüglich des
  Rands, den der Laserkopf für den Zeilenversatz braucht; jede gesendete
  Position bleibt auf dem Bett. Die Zustimmung gilt je Teil und wird nicht
  gesichert. „Auf Bauraum skalieren“ verkleinert alle Teile gemeinsam und
  lässt diesen Rand frei. Liegt eine Gravur ohne Zustimmung zu nah am linken
  oder rechten Rand, bietet die App an, sie 1 mm nach innen zu versetzen.
- Drehachse wie im Java-Treiber: Job-Modus `ESC M 0x10`, temporärer
  Referenzpunkt Mitte (`ESC a 0x15`), Materialradius in 0,01 mm
  (`ESC R`), Y als Drehwinkel mit 6400 Schritten je Umdrehung, ungespiegelt.
  Die 6400 Schritte sind im Java-Treiber als Schätzung markiert; der
  Durchmesser muss 5–1000 mm betragen, das Motiv darf nicht höher als der
  Umfang sein. Vor dem Start „Adjust rotary temp“ am Gerät; die App nennt den
  nötigen Freiraum links und rechts. Am Gerät noch nicht validiert.
- Externe SVG-Bilder (`<image>` mit `href`/`xlink:href` als relativer oder
  absoluter Dateipfad oder `file://`-URL) werden einmalig beim Import relativ
  zum Ordner der SVG-Datei aufgelöst und als `data:`-URI eingebettet; das
  Projekt bleibt so ohne die Bilddateien portabel. Nur diese Attributwerte
  ändern sich, der übrige SVG-Text bleibt unverändert. Unterstützt werden PNG,
  JPEG, GIF, WebP und SVG (Format nach Dateiinhalt), je Bild bis 10 MB und
  insgesamt bis 20 MB SVG-Größe. `http(s)`-Adressen werden nicht abgerufen.
  Fehlende, zu große oder nicht unterstützte Bilder brechen den Import nicht
  ab, sondern werden als Hinweis angezeigt und bleiben unverändert verknüpft
  (also unsichtbar). Bereits gespeicherte Projekte werden nicht nachträglich
  aufgelöst.
- Rasterbilder (PNG, JPEG, BMP, GIF) werden als SVG mit einem eingebetteten
  `<image>` importiert. Die Größe ergibt sich aus der Auflösung in der Datei
  (PNG `pHYs`, JPEG JFIF- oder Exif-Dichte, BMP Pixel je Meter); fehlt sie,
  gilt wie im Java-`JPGPNGImporter` fest 72 DPI (mit Hinweis). BMP wird
  verlustfrei als PNG eingebettet, JPEGs mit Exif-Drehung oder CMYK werden
  gedreht bzw. als RGB-JPEG (Qualität 95) neu kodiert, da resvg beides nicht
  beherrscht. Eingebettet höchstens 20 MB SVG; animierte GIFs zeigen nur das
  erste Bild.
- G-Code (`.nc`, `.gcode`) wie im Java-`GCodeImporter`: `G0` bewegt ohne zu
  zeichnen, `G1` zeichnet Linien, `G2`/`G3` Bögen im/gegen den Uhrzeigersinn,
  `G20`/`G21` Zoll/mm; Koordinaten sind mm auf dem Arbeitsbett, Y nach unten,
  ungespiegelt; der Ursprung zählt wie beim Java-Pfad (`moveTo(0, 0)`) zur
  Ausdehnung, so bleiben absolute Positionen erhalten. `M3`/`M5`, `S`, `F`
  und `Z` werden ignoriert, die Bahn ist ein roter Pfad (0,1 mm). Abweichend
  vom Java-Code (dort TODO bzw. fehlerhaft): `G90`/`G91`, Bögen mit `R`,
  `I`/`J` relativ zum Bogenanfang (`G90.1` absolut wie in Java), `G0`–`G3`
  auch einstellig, Kleinbuchstaben sowie Kommentare in `( )` und nach `;`.
- Autofokus, Druckluft und Absaugung: Der Java-Treiber enthält dafür nur
  Platzhalter (`setFocus`, `setPurge`, `setVentilation` senden keine Bytes,
  `isAutoFocus` ist nicht implementiert); das LTT-Protokoll dafür ist nicht
  dokumentiert. Der Rust-Treiber sendet daher ebenfalls nichts. Stattdessen
  zeigt die App nach dem Senden den Gerätehinweis (`jobSentText` aus den
  VisiCut-Einstellungen, beim FAU-Gerät „Autofokus machen, Druckluft an“).
  Für die Druckluft ist der Ausgang (Pin) am Gerät unbekannt; sie wird nicht
  weiter verfolgt (siehe Hinweise aus dem Herstellertreiber).
- SVG und `.vcr` werden unterstützt. Version 0.2 ergänzt eine native
  AppKit-/SwiftUI-Oberfläche und eine Auswahl der FAU-LTT-Materialprofile.
  VisiCut-PLF-Dateien werden mit Geometrie und den Zuordnungen der SVG-Teile
  übernommen (`src/import/plf/mappings.rs`). Die Laser-Einstellungen fehlen,
  weil VisiCut sie lokal pro Gerät, Material und Stärke speichert; die Schritte
  erhalten die Standardwerte. Parametrische SVG nur mit Standard- bzw.
  gespeicherten Parameterwerten. Allgemeiner Materialbibliothek-Import
  und andere Gerätetreiber fehlen. Nur der LTT iLaser 4000
  (1000 × 600 mm, 4000 DPI) wird unterstützt; andere Geräte werden beim
  Import abgewiesen.
- PDF-Import (neu gegenüber Java-VisiCut, das kein PDF liest): Seite 1 wird
  mit `hayro-svg` (reines Rust, MIT/Apache-2.0) in SVG umgewandelt; Pfade,
  Farben, Linienstärken und eingebettete Bilder bleiben erhalten, Text wird zu
  Glyphenkonturen. Maßstab aus der CropBox in pt (× 25,4/72 mm); die Seite
  wird auf den sichtbaren Inhalt (mit Strichbreite) zugeschnitten, damit eine
  Zeichenfläche wie A4 nicht als Motivrahmen gilt. Linienstärke 0
  (PDF: dünnste Linie) wird zu 0,1 mm. Clip-Pfade bleiben erhalten und werden
  beim Schneiden berücksichtigt; Soft-Masks bleiben für die Vorschau erhalten,
  verhindern aber das Schneiden (Hinweis beim Import).
- EPS/PS: Wie Java-VisiCut (`EPSImporter`) liest ein eingebauter, bewusst
  begrenzter PostScript-Interpreter (`src/import/eps/`) die Datei ohne
  Zusatzprogramm und gibt SVG aus. Größe aus `%%BoundingBox:` (sonst
  `%%PageBoundingBox:`, Zeilen mit `(atend)` werden übersprungen; ohne Angabe
  800 × 600 pt mit Hinweis), 1 pt = 25,4/72 mm. Der viewBox ist in pt, der
  Ursprung liegt links unten in der BoundingBox, y zeigt nach unten (wie bei
  der Ghostscript-Umwandlung). Unterstützt:
  - Operand- und Dictionary-Stack: `pop exch dup copy index roll`, `def load`
    (nur das Benutzerwörterbuch, kein `begin`/`end`)
  - Arithmetik und Vergleiche: `add sub mul div neg abs sqrt sin cos`,
    `eq ne lt le gt ge not true false`
  - Prozeduren und Schleifen: `{ }`, `exec if ifelse repeat for`
  - Pfade: `newpath moveto rmoveto lineto rlineto curveto rcurveto closepath
    arc arcn rect`; Malen: `fill eofill stroke`
  - Farben (nach RGB): `setrgbcolor setgray setcmykcolor`; `setlinewidth`
    (0 wird zu 0,1 mm)
  - Matrizen: `gsave grestore translate scale rotate concat matrix setmatrix`
  - ohne Wirkung: `showpage bind`

  Nicht unterstützt sind Text (`show` usw.), Schriften (`findfont`,
  `setfont` usw.), Bilder (`image`, `colorimage`), Clipping, `[ ]`-Arrays,
  `<< >>`-Dictionaries, `loop`, `exit` und Binär-EPS mit DOS-Header. Trifft
  der Interpreter auf einen solchen Operator, wird die Datei mit Ghostscript
  (`-sDEVICE=pdfwrite -dEPSCrop -dSAFER -dNoOutputFonts`, 60 s Zeitlimit,
  temporäre Datei im Temp-Ordner) in PDF umgewandelt und wie PDF importiert.
  Gesucht wird im `PATH`, unter macOS zusätzlich in `/opt/homebrew/bin` und
  `/usr/local/bin`, unter Windows in `Programme\gs\*\bin`. Ohne Ghostscript
  scheitert der Import mit einer Meldung, die den Operator nennt (z. B.
  „Text-Operator „show“ wird nicht unterstützt“) und auf Ghostscript verweist.
- DXF (ASCII und binär, R12 bis aktuell) wird mit einem eigenen Parser in eine
  SVG in Millimetern umgewandelt (`src/import/dxf.rs`). Anders als VisiCuts
  kabeja-Import wird `$INSUNITS` beachtet; Zeichnungen ohne Einheit gelten wie
  in Java als Millimeter. Ebenen werden Inkscape-Ebenen, ACI-/True-Color-Farben
  (BYLAYER/BYBLOCK aufgelöst) Linienfarben, Linientypen Strichmuster.
  Unterstützt: LINE, LWPOLYLINE/POLYLINE (Bögen), CIRCLE, ARC, ELLIPSE, SPLINE,
  INSERT/MINSERT (verschachtelt), DIMENSION, LEADER, TEXT/MTEXT/ATTRIB,
  SOLID/TRACE, 3DFACE und HATCH (als Fläche, Muster werden nicht gezeichnet).
  Netze, 3D-Körper, Bilder und unendliche Linien werden mit Hinweis
  ausgelassen; ausgeschaltete/gefrorene Ebenen und der Papierbereich ebenfalls.

Dies ist ein ausführbarer Anfang der Portierung mit durchgehendem
SVG→Rust→LTT-Workflow, keine vollständige Funktionsparität mit VisiCut.
Vor Produktionseinsatz ist ein beaufsichtigter Vergleich mit dem
Java-Treiber am tatsächlichen Gerät erforderlich.

## Auftragsvorschau und Dauer

Die Vorschau entsteht aus den für den Job verwendeten Konturen und
Schwarz/Weiß-Rasterpixeln. Schnittkonturen erscheinen rot, Gravurpixel blau und Markierkonturen violett.
Die Schätzung verwendet die quantisierten Vektorwege und die tatsächlichen
Rasterzeilen einschließlich Overscan, nomineller Rückfahrt und Durchgängen.
Rasterzeilen erhalten wie im Java-Treiber einen Zuschlag von 0,1 Sekunden,
jede Kontur die Verweilzeit des Geräts am Konturstart (Standard 50 ms).
Die Geschwindigkeiten werden für die Schätzung wie für ESC-S auf Zehntelprozent
quantisiert. Nicht modelliert sind die exakten Beschleunigungsprofile,
Gerätestart, Übertragungszeit und Bedienpausen. Keine Zeitmessung am Gerät.

Projektformat 2 enthält optional `steps`: bis zu 64 Schritte (Schneiden,
Markieren oder Gravieren, auch mehrere derselben Art), mit nullbasierten
SVG-Objektindizes oder Farbregeln und eigenen Parametersätzen.
Ein fehlendes oder leeres `steps` behält die bisherige Ganzmotiv-Bearbeitung bei.
Leere Objektauswahlen innerhalb expliziter Schritte werden übersprungen;
bei vollständig leerem Auftrag oder ungültigen Objektindizes wird kein Job
erzeugt. Wie in VisiCut darf ein Objekt in mehreren Schritten vorkommen und
wird dann von jedem bearbeitet. Jeder Import ersetzt vorhandene Zuordnungen; eine PLF-Datei
bringt ihre eigenen mit.

PLF-Zuordnungen werden je Teil nach VisiCuts Regeln übersetzt: Filter werden
gegen die Objekte des eigenen Teils ausgewertet. Die Bedingungen bleiben als
Regel erhalten, wenn sie im ganzen Motiv genau diese Objekte treffen; sonst
übernimmt der Import die Objekte fest. Der Rest eines Teils und die Ignorier-
Einträge werden ebenfalls als feste Objektliste übernommen. Ein Teil ohne
lesbare Zuordnung erhält keinen Schritt. Ohne übernommenen Schritt entsteht
ein leerer Schritt, damit nicht das ganze Motiv bearbeitet wird.

Der Zeitslider verwendet Bewegungen aus der Erzeugung der tatsächlichen
LTT-Daten. Jeder Vektorschritt wird nach 500-DPI-Quantisierung erfasst,
Rasterzeilen einschließlich Overscan und Leerfahrten. Wiederholte
Rasterdurchgänge teilen die gespeicherte Geometrie. Vektordurchgänge sind wie
in Java je Kontur verschränkt und bilden daher einen Ablauf ohne getrennte
Durchgänge; Zeitabschnitte bilden die Reihenfolge ab.
Der LTT fährt zur Referenz nach oben rechts, während die Auftragskoordinaten
von oben links zählen. Jeder Gerätejob beginnt deshalb mit der Anfahrt ab
(1000, 0) mm; innerhalb eines Jobs wird die letzte Position fortgeschrieben.
„Kürzeste Leerfahrten“ sucht den ersten Pfad ebenfalls ab dieser Position.
Pausen zwischen den getrennt zu startenden Gerätejobs sind nicht bekannt. Die
Simulation sendet keine Daten.

Die Bounding Box im Header ist wie `LaserJob.getBoundingBox` die des
tatsächlichen Inhalts (Vektorpunkte bzw. Rasterbereich), nicht die der
SVG-Seite.

Gerätenamen beginnen direkt mit `Cut_`, `Engrav_` bzw. `Mark_`, ohne zusätzlichen
VC-Präfix, und werden auf 15 ASCII-Zeichen begrenzt. Der Präfix bleibt beim
Kürzen erhalten. Alle Teiljobs werden vor dem ersten Netzwerkzugriff geprüft.
Jeder hat eigenen Header, BYE, Prüfsumme, Länge und deaktivierten Autostart.
Bei einer fehlgeschlagenen Übertragung stoppt die Folge; die Fehlermeldung
nennt den betroffenen und bereits übertragenen Teil. Es gibt weder eine
Gerätequittung noch automatisches Fortsetzen oder eine automatische Wiederholung.

## Zeilenversatz kalibrieren

Das Testmuster (Lasercutter → Maschine → „Zeilenversatz kalibrieren“) ist
65 × 70 mm groß und liegt bei X 50 / Y 20 mm (35 mm Platz für den Überlauf
bei voller Geschwindigkeit). Je Tabellen-Geschwindigkeit 10 % (oben) bis
100 % (unten) graviert es fünf Blöcke aus je acht 0,5-mm-Balken
bidirektional mit −2, −1, 0, +1, +2 Pixeln (je 0,05 mm) zusätzlich zur
Tabelle; ein Dreieck markiert den mittleren Block, ein Balken links die
Geschwindigkeit (1 mm je 10 %). Das sind 50 Schritte, ein Rasterteil je
Block. Der Block mit den geradesten Balkenkanten wird je Zeile eingetragen;
„Übernehmen“ setzt den Tabellenwert so, dass der Treiber genau diesen
Versatz erzeugt. Liegt der beste Block am Rand, das Muster nach dem
Übernehmen erneut gravieren.

## Byte-Vergleich mit Java

`tests/java_parity.rs` vergleicht die Rust-Ausgabe Byte für Byte mit
Referenzaufträgen des originalen Java-VisiCut (LibLaserCut-LTT-Treiber,
FAU-Gerät, `scripts/java-parity`). Jeder Fall in `tests/java_parity/` enthält
die SVG, die Einstellungen (`case.properties`) und `expected.ltt`. Abgedeckt
sind Rechteck, Kreisbefehl, Bézierkurven, verschachtelte und offene Konturen,
Durchgänge, mehrere Parametersätze, Markieren sowie Gravur mit
Floyd-Steinberg, Halbton, Halbton aufgehellt (einseitig, von unten), Geordnet,
Mittelwert (Helligkeit, Invertierung) und Raster einschließlich eines
eingebetteten Graustufenbilds. Die Rasterfälle liegen auf ganzen Pixeln, weil
Java2D und tiny-skia schräge oder gebrochene Kanten verschieden rastern. Der
Fall „Geordnet“ enthält kein reines Weiß, und bei der 3D-Gravur wird nur der
Header verglichen; beides sind die oben beschriebenen bewussten Abweichungen.
Rust schickt pro Verfahren einen eigenen Auftrag; die Fälle enthalten daher je
ein Verfahren. Neu erzeugen:
`bash scripts/java-parity/generate.sh` (Java 17+, Maven, Submodul LibLaserCut).

## Hinweise aus dem Herstellertreiber iLaser 3000

Ausgewertet wurde der Windows-Druckertreiber „iLASER-3000_S“ 6.19.0 von LTT
(10. Januar 2023): Konfigurationsdateien und die Befehlsfolgen der
Treiber-DLL. Aus dem Paket ist nichts im Repository; festgehalten sind nur
Protokollfakten. Sie gelten für den iLaser 3000 und sind für den iLaser 4000
**nicht bestätigt**. VisiCutR sendet keinen der folgenden Befehle.

- Befehlsvorrat des Treibers: `ESC v`, `ESC F`, `ESC a`, `ESC M`, `ESC l`,
  `ESC n`, `ESC O`, `ESC Q`, `ESC D`, `ESC R`, `ESC C`, `ESC T`, `ESC N`,
  `ESC V`, `ESC E`, `ESC J`, `ESC S`, `ESC P`, `ESC 0`/`ESC 1` (Rasterzeile
  mit Länge + 8), `ESC BYE` mit additiver 16-Bit-Prüfsumme und Länge sowie
  `PS PD PU PA PR PJ PE PF` – deckungsgleich mit LibLaserCut. Zusätzlich:
  `ESC A`, `ZA`, `ESC f`, `ESC K`, `ESC I`.
- Druckluft `ESC A <Byte>`: nur wenn der Treiber-Schalter `AirBlow` = 1 ist;
  das Byte kommt aus `AirBlowFlag` und gilt je Stift/Parametersatz. Es folgt
  auf `ESC J` (Leistung), `ESC S` (Geschwindigkeit) und `ESC P` (PPI) des
  Satzes. Vor `ESC BYE` sendet der Treiber `ESC A 00`. Welcher Ausgang
  (Pin) am iLaser 4000 die Druckluft schaltet, ist unbekannt; die Druckluft
  über `ESC A` wird deshalb nicht weiter verfolgt.
- Z-Achse `ZA <int32>`: nur bei `ZaxisMode` = 1, an derselben Stelle vor
  `ESC A`. Wert = `ZaxisOffset / 100 / (ZaxisPitch × 10⁻⁸)`, also ein Offset
  je Satz in Motorschritten; vor `ESC BYE` folgt `ZA 0`.
- Für Absaugung gibt es keinen Befehl.
- In der mitgelieferten Konfiguration sind `AirBlow` und `ZaxisMode` nicht
  gesetzt und `ZaxisPitch` fehlt; der Treiber sendet beides dort also nicht.
- Weitere Werte des 3000 (700 × 500 mm): `RotaryRDPI=663`, Beschleunigung
  1260 mm/s², Höchstgeschwindigkeit 400 mm/s, Gravur-Überlauf 3,5–35 mm
  (wie LibLaserCut), eigene Gravurverschiebung je Geschwindigkeit.

Die Firmware des iLaser 4000 versteht `ZA`, `ESC A`, `ESC f` und `ESC I`,
aber nicht `ESC K` (siehe „Zusatzbefehle“ im nächsten Abschnitt). Richtung
und Grenzen der Z-Achse muss vor einer Nutzung ein beaufsichtigter Test
zeigen.

## Gerätesoftware des iLaser 4000 (Firmware-Analyse)

Grundlage: ein Abbild der Steuerungs-CF-Karte eines iLaser 4000 (Stand
24.06.2019, Steuerprogramm „V4S 8.20b“ vom 30.03.2017), das neuere
Steuerprogramm „V4S 8.23b“ (29.03.2019), der Windows-Treiber „iLASER-4000“
6.5 (Mai/Juni 2019, auch im Treiberpaket vom 26.01.2023 enthalten) und
Beschleunigungsmessungen am Gerät. Nichts davon liegt im Repository;
festgehalten sind nur Fakten für spätere Versionen. Ein Herstellerhandbuch
zum Format wurde zum Verständnis gelesen, aber nicht übernommen. 8.23b
ändert gegenüber 8.20b nach den Meldungstexten die Türüberwachung
(„Abnormal door open“), Laserfehler- und Verfahrbereichsmeldungen
(„Out of table range“); Befehle und Auflösung bleiben gleich.

**Aufbau.** Die Steuerung ist ein PC mit FreeDOS. `AUTOEXEC.BAT` startet
Netzwerk, Update-Prüfung und je nach Hardware-Jumpern (Port `0x339`, Bits
2–3) eines der Programme `ILS3A0…3.EXE` (Borland C++ 1991); das Modell
steht in `VERSION.<n>` (z. B. 9 = `i4000ADV` → `ILS3A2.EXE`). Jedes Modell
hat `<Modell>.CFG` (Achsen, Geschwindigkeiten, Beschleunigungen),
`<Modell>.SFT` (Rasterversatz-Tabellen des Controllers) und `<Modell>.USR`
(Bedienwerte wie `ArcComp`, Tickle). Aufträge kommen als Bytes über eine
ISA-Karte (Port `0x33a`); die Software prüft `LTT` am Anfang und `ESC BYE`
am Ende.

**Befehlsauswertung (`ILS3A2.EXE`).** `ESC` + Zeichen über eine Sprungtabelle
für `0`, `1`, `A`–`F`, `H`–`J`, `L`–`T`, `V`, `W`, `Y`, `a`, `f`, `l`, `n`,
`v`; `P` + Zeichen für `A`–`F`, `J`, `M`, `R`, `S`, `U`, `s`; außerdem
`G…` und `Z…`. Bestätigt sind:

- `ESC S` nimmt nur 1 … 1000 an (sonst ignoriert) und speichert Wert × 4.
- `PE` (und `PM`) speichert Wert × 4 **ohne** Grenzprüfung; VisiCutR
  begrenzt selbst auf 1 … 1000.
- `PJ` setzt den Kurvenmodus, `PF` beendet ihn. Gerade Stücke (`PR`) fahren
  im Kurvenmodus mit `PE`, sonst mit `ESC S`; beim Schneiden wird durch
  `vspeedfactor` geteilt, beim Gravieren nicht.
- Kreisbögen (`PB`/`PC`) nutzen **immer** `ESC S` und ignorieren `PE`.
  LibLaserCut und VisiCutR senden vor `PJ PB … PF` deshalb zu Recht nur
  ein reduziertes `ESC S`.
- Fahrten mit ausgeschaltetem Laser nutzen einen festen Freifahrt-Wert der
  Konfiguration, nicht `ESC S`. Wie schnell genau, ist nicht ermittelt; die
  Zeitschätzung rechnet Leerfahrten weiter wie Java.
- `ESC P <int16>`: Werte unter 128 sind der Pulsabstand in 1/4000 Zoll
  (Java und VisiCutR senden 4, also 1000 PPI). Ab 128 gilt der Wert als
  PPI, der Abstand ist dann 4000 / PPI gerundet. Der kleinste Abstand ist 1,
  also höchstens 4000 PPI (`maxppi=4000`). Der Wert gilt je Stift
  (`ESC N`).
- Vektorkoordinaten (`PA`/`PR`) zählen immer in 1/4000 Zoll; eine weitere
  Auflösungseinstellung gibt es in der Firmware nicht. `ESC D` stellt nur
  den Pixelabstand der Rasterzeilen ein.

**Zusatzbefehle (`ILS3A2.EXE` 8.20b und 8.23b gleich).** Befehle, die die
Herstellertreiber über LibLaserCut hinaus kennen. VisiCutR sendet keinen
davon.

- `ESC I <Länge> <Daten>`: Infoblock, den die Firmware ungelesen
  überspringt. Die Länge ist 1 Byte, nach `ESC v` mit Hauptversion ≠ 0
  2 Byte (Big Endian). `ESC v <a> <b> <c>` meldet die Formatversion
  (Anzeige „Format=abc“). Der 4000-Treiber sendet entweder `ESC v 01 01 02`
  oder `ESC I 01 7E`.
- `ESC f <Maske>`: je Stift ein Bit, das höchstwertige für den ersten Stift
  (`ESC N` 0). `ESC V` löscht die Maske; der 4000-Treiber sendet `ESC f`
  direkt nach `ESC V`, nur wenn eine Treiberoption gesetzt ist. Das passt
  zu den `_F`-Varianten des Treibers („fest einstellbare Pulsfrequenz beim
  Schneiden“, siehe Treibervarianten). Für markierte Stifte gibt die
  Firmware im Vektormodus keinen Leistungswert aus. Stattdessen pulst sie
  den Laser über einen Zeitgeberbaustein: `ESC P` zählt dann als Frequenz
  (Wert / 10), die Pulsbreite folgt aus Leistung (`ESC J`) und Frequenz.
  Einheiten nicht ermittelt.
- `ESC K`: steht in keiner Sprungtabelle (8.20b und 8.23b); die Firmware
  meldet „Error: bad command“. Nur der Treiber des 3000 sendet ihn, der des
  4000 nicht.
- `ESC A <Byte>`: schreibt das Byte als „Aux GPO“ in ein Ausgangsregister
  der Steuerkarte, je Bit ein Ausgang. Welcher Ausgang die Druckluft
  schaltet, ist weiter unbekannt.
- `ZA <int32>` fährt die Z-Achse auf eine absolute Lage, `ZR <int32>`
  relativ, `ZO` auf 0; andere `Z…` gelten als falscher Befehl. Der Wert
  zählt in Schritten von `zpitch` = 0,001002 mm (etwa 998 Schritte je mm).
  Nach dem Autofokus setzt die Firmware die Z-Lage auf 0: `ZA` ist also ein
  Versatz zum Fokuspunkt, `ZA 0` und `ZO` fahren in den Fokus zurück. Das
  passt zum Treiber (`ZaxisOffset` je Satz, am Ende `ZA 0`). Richtung des
  Vorzeichens und Grenzen sind nicht ermittelt. Die 4000-Treiber `_S` und
  `_S_F` haben `ZaxisMode=0` und `AirBlow=0`, senden beides also nicht.

**Konfiguration `I4000ADV.CFG` (iLaser 4000).** `xypitch` 0,003175 mm
(8000 Schritte/Zoll, der Treiber sendet 4000-DPI-Werte), Verfahrweg
X −20 … 1020 mm, Y 0 … 600 mm, `velrange` 80, `xmaxspeed` 4000,
`ymaxspeed` 1000, `vspeedfactor` 6. Damit sind 100 % Gravieren
80 × 2 × 4000 × 0,003175 = 2032 mm/s und 100 % Schneiden 2032 / 6 =
338,67 mm/s (= `nominalCuttingSpeed` des FAU-Geräts). Weitere Werte:
`vxacc` 1,8 g, `vyacc` 0,24 g (der kleinere gilt für Start/Stopp-Vektoren),
`vlowspeed` 0,2 %, `rxacc` 5 g, `pddelay` 50 ms (Verweilzeit nach dem
Anfahren eines Konturstarts), `scurve` 20, `ArcComp` 1 in `I4000ADV.USR`
(schräge Fahrten mit 0,707-facher Geschwindigkeit der längeren Achse).
Alle Rasterversatz-Tabellen in `I4000ADV.SFT` sind 0: Der Controller
korrigiert den Zeilenversatz nicht, das muss der Treiber tun.

**Verbundene Kurven.** Gemessen und im Programm sichtbar: Zwischen zwei
`PE`-Werten ändert der Controller die Geschwindigkeit mit fester Rampe von
0,1 g, je zur Hälfte vor und nach dem Knoten, unabhängig von `vxacc`/
`vyacc`. Er kennt nur das nächste Segment; reicht der Weg zum Bremsen nicht,
bremst er härter (gemessen etwa 0,13 g), stürzt aber nicht ab. LibLaserCut
plant mit 2000 mm/s² und sendet je Segment den Mittelwert der Knoten­
geschwindigkeiten; am Kurvenende reicht der Bremsweg damit immer, bei langen
Verzögerungen bremst der Controller härter als seine Rampe. Die Option
„Firmware 0,1 g“ vermeidet das.

**Treiber 6.5 (`LTTiLASER-4000_S.ini`).** `JointCurves=0` (der
Herstellertreiber nutzt verbundene Kurven standardmäßig nicht),
`EngraveShiftTbl_L2R/R2L` −3 … −11 und `EngraveExtraSpaceTbl`
3,5 … 35 mm für 10 … 100 % (VisiCutR: 3,5 … 35 mm, quadratisch, dazwischen
gleich oder größer), Kurvenwinkel-Tabelle mit 15 Stufen bis 180°.
Die Zeilenversatz-Tabelle unterscheidet sich von der des FAU-Geräts
(−2 … −23); deshalb ist sie je Gerät einstellbar und kalibrierbar.

**Treibervarianten 6.5.** Laut Novograv (Januar 2023) gibt es vier:
`_S` graviert und schneidet mit 1000 DPI Systemauflösung
(`ResoList`/`PPIList` 166 … 1000); `_C` schneidet nur, dafür mit 4000 DPI
(`ResoList`/`PPIList` 667 … 4000); `_S_F` und `_C_F` arbeiten wie diese,
aber mit fest einstellbarer Pulsfrequenz beim Schneiden (`ESC f`). Die
Firmware unterscheidet die Varianten nicht: Sie erhält nur feinere
Koordinaten und andere `ESC P`-Werte. VisiCutR rundet Vektoren wie Java auf
500 DPI und schneidet mit 1000 PPI. Feinere Vektoren bis 4000 DPI und bis
zu 4000 PPI wären ohne Änderung der Firmware möglich, sind aber nicht
erprobt.

**Stempel im Treiber 6.5.** Der Dialog hat „Stempel“ mit einem Feld
„Offset“ (`StampOffset`, Standard 0), dazu „Invertieren“ (`Invert`,
`InvertByVector`, `InvertExpand=50`) und „Spiegeln“ (`Mirror`). Der Treiber
nimmt den Offset modulo 15, also 0 … 14 Pixel. Beim Rastern trägt er die
Gravurfläche in so vielen Schritten mit einem 3 × 3-Fenster ab (Puffer von
16 Zeilen, je nach Richtung von oben oder unten). So erhält jedes Pixel
seinen Abstand zur nächsten stehenbleibenden Fläche, und Pixel nahe der
Kante werden schwächer graviert als innen: Es entsteht eine schräge Schulter
statt einer senkrechten Kante. Wie die Stufen zum Gerät kommen
(vermutlich über die 14 Werte der `PowerScale`), ist nicht untersucht.
`InvertExpand` erweitert die invertierte Fläche um einen Rand (Einheit nicht
ermittelt), `InvertByVector` wählt ein zweites Invertierverfahren.

VisiCutR bildet die Schulter als Rasteroption „Stempel-Schulter“ in mm nach
(`RasterSettings::shoulder_mm`, 0 … 3 mm, `raster::shoulder`). Als graviert
gilt ein Pixel mit Grauwert unter 128; der Abstand zur nächsten
stehenbleibenden Fläche wird als Chamfer-Abstand (1, √2) bestimmt, damit
runde Formen rund bleiben. Die Leistung eines Pixels im Abstand d wird mit
d / (Breite in Pixeln + 1) multipliziert; ab der vollen Breite gilt die
ganze Leistung. Der Bildrand zählt als graviert. Bei 3D-Gravur ergibt das
eine Leistungsrampe, bei Halbton-Rasterung eine Rampe der Punktdichte. Mit
0 mm (Standard, auch in älteren Projekten) bleiben die Bytes unverändert.
Am Gerät ist die Schulter noch nicht erprobt.

**Zeitschätzung.** Seit 0.7 enthält sie die Verweilzeit am Konturstart
(`pierce_delay_ms`, Standard 50 ms wie `pddelay`) und rechnet Gravieren mit
dem 6-Fachen der Schneidgeschwindigkeit (Java: 6,4).
