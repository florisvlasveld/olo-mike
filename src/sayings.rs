//! What people say for a menu command besides its own name, in English and
//! Dutch: “sla het bestand op” for Save, “make this bold” for Bold. Olo's
//! menus are in English, and few people know them word for word.
//!
//! The words must fit a saying from start to end, so talk that only has a
//! command's words in it (“ik heb het bestand al opgeslagen”) fits none.
//! `tests/eval/everyday.json` and `everyday-2.json` have sentences to judge
//! this list by, written without a look at it (`examples/everyday.rs`).

/// Words that do the same in a saying, by the name a saying has them under.
const SETS: &[(&str, &[&str])] = &[
    ("make", &["make", "maak", "create", "start", "begin", "insert", "add"]),
    ("new", &["new", "nieuw", "nieuwe", "another", "ander", "andere", "extra", "nog", "fresh"]),
    // (To open another file is to choose one.)
    ("fresh", &["new", "nieuw", "nieuwe", "fresh"]),
    ("file", &["file", "files", "document", "bestand", "bestanden", "documentje", "bestandje", "item", "items"]),
    ("dir", &["folder", "map", "mapje", "directory", "folders", "mappen"]),
    ("page", &["page", "pagina"]),
    ("text", &["text", "tekst", "word", "woord", "words", "woorden", "sentence", "zin", "line", "regel", "paragraph", "alinea", "title", "titel", "kop", "heading", "letters"]),
    ("it", &["it", "them", "selection", "selectie", "hier", "here", "allemaal"]),
    (
        "thing",
        &[
            "it",
            "them",
            "selection",
            "selectie",
            "file",
            "files",
            "document",
            "bestand",
            "bestanden",
            "folder",
            "folders",
            "map",
            "mappen",
            "text",
            "tekst",
            "item",
            "items",
            "woord",
            "word",
            "zin",
            "sentence",
            "one",
            "ones",
            "piece",
            "part",
            "stuk",
            "stukje",
            "deel",
        ],
    ),
    ("show", &["show", "toon", "bekijk", "view", "open", "display", "geef", "see", "zie"]),
    ("go", &["go", "ga", "jump", "spring", "naar"]),
    ("to", &["to", "naar", "into", "in", "as", "als", "op", "with", "met"]),
    ("my", &["my", "mijn", "m", "its", "zijn"]),
    // (Never “raam”: “doe het raam dicht” is about the room.)
    ("window", &["window", "venster"]),
    ("tab", &["tab", "tabblad", "tabje"]),
    ("next", &["next", "volgende", "volgend"]),
    ("last", &["last", "laatste", "previous", "vorige"]),
    ("prev", &["previous", "vorige", "vorig", "prior"]),
    ("picture", &["picture", "image", "photo", "afbeelding", "plaatje", "foto", "figuur", "illustratie"]),
    ("list", &["list", "lijst", "lijstje"]),
    ("name", &["name", "naam"]),
    ("sort", &["sort", "order", "arrange", "sorteer", "orden", "rangschik", "sorteren", "ordenen"]),
    ("by", &["by", "op", "volgens"]),
    ("bigger", &["bigger", "larger", "groter", "grotere"]),
    ("smaller", &["smaller", "kleiner", "kleinere"]),
    ("change", &["change", "wijzig", "verander", "edit", "pas", "bewerk"]),
    ("end", &["end", "einde", "eind", "bottom", "onderkant", "onderaan"]),
    ("begin", &["beginning", "begin", "start", "top", "bovenkant", "bovenaan"]),
    ("whole", &["text", "tekst", "file", "document", "bestand", "page", "pagina", "list", "lijst", "folder", "map", "website", "article", "artikel", "window", "venster"]),
    ("of", &["of", "van", "in"]),
];

/// A command and what is said for it.
struct Saying {
    /// The command's name, with the menus it is under where that tells it
    /// from another's (“go forward” in Tracker isn't Mail's Forward). Of
    /// several, the first the app has.
    labels: &'static [&'static str],
    /// Only while something is selected: “make this bold” is about that.
    /// With nothing selected, the model may know what “this” is.
    selected: bool,
    /// Words in order. `a|b` is either, `$new` one of a set, `?` at the end
    /// may be left out. Articles, “this” and “please” are gone by now.
    said: &'static [&'static str],
}

const fn s(labels: &'static [&'static str], said: &'static [&'static str]) -> Saying {
    Saying { labels, selected: false, said }
}

const fn on_selection(labels: &'static [&'static str], said: &'static [&'static str]) -> Saying {
    Saying { labels, selected: true, said }
}

const SAYINGS: &[Saying] = &[
    // Files and windows.
    s(
        &["save as"],
        &[
            "sla $file? op als",
            "opslaan als",
            "bewaar $file|it? als",
            "save|keep $file|it? as|under different|new|$new? $name?",
            "sla $file? op|onder onder|met|op? $new $name op?",
            "$file? opslaan|bewaren onder|met $new $name",
            "bewaar $file|it? onder|met $new $name",
        ],
    ),
    s(
        &["save"],
        &[
            "sla $file|$text|$page|wijzigingen|werk|alles? op",
            "$file|$text|$page|wijzigingen|werk? opslaan|bewaren|saven",
            "bewaar $file|$text|$page|wijzigingen|werk|it?",
            "save $my? $file|$text|$page|changes|work|progress|it",
            "save $file|$it? $my? changes|work",
            "sla $my wijzigingen|werk|$file op",
            "bewaar $my wijzigingen|werk|$file",
        ],
    ),
    s(&["new window"], &["$make|open? $new $window", "$new $window openen|maken", "open $window erbij"]),
    s(&["new tab"], &["$make|open? $new $tab", "$new $tab openen|maken", "open $tab erbij", "$tab toevoegen|openen", "voeg $new? $tab toe"]),
    s(&["new terminal"], &["$make|open? $new terminal|shell|terminalvenster $window?", "$new terminal|shell|terminalvenster openen|maken", "$make|open? $new $window", "$new $window openen|maken"]),
    s(
        &["new folder"],
        &["$make $new? $dir aan|toe|here|hier?", "$make hier $new? $dir aan?", "$new $dir", "$new? $dir maken|aanmaken|toevoegen", "voeg $new? $dir toe", "$make it? $new $dir here|hier"],
    ),
    s(
        &["new message", "new conversation"],
        &[
            "$make|open|write|compose|schrijf? $new mail|email|mailtje|bericht|message|berichtje",
            "$new mail|email|mailtje|bericht|message|berichtje schrijven|maken|opstellen",
            "compose|schrijf|write mail|email|mailtje",
        ],
    ),
    s(&["new rich text"], &["$make|open? $new|empty|blank|leeg rich|opgemaakt|opgemaakte text|tekst|document document|file?"]),
    s(
        &["new"],
        &["$make $new $file aan?", "open $fresh $file", "maak|make|create $file aan?", "$new $file maken|aanmaken|beginnen", "$fresh $file openen?", "$file aanmaken", "$make $new? empty|blank|leeg $file", "empty|blank|leeg $file"],
    ),
    s(&["open"], &["open $file|$dir", "$file|$dir openen", "openen"]),
    s(&["close tab", "terminal close"], &["sluit|close $tab", "$tab sluiten|dichtdoen", "doe $tab dicht"]),
    s(&["close"], &["sluit|close $file|$dir|$window|it?", "$file|$dir|$window sluiten|dichtdoen", "doe $file|$dir|$window dicht"]),
    s(
        &["quit"],
        &[
            "sluit|stop app|programma|applicatie? helemaal? af",
            "app|programma|applicatie? afsluiten",
            "verlaat|exit|quit|leave app|application|program|programma|applicatie",
            "exit",
            "stop|beëindig app|programma|applicatie",
            "stoppen met app|programma",
        ],
    ),
    s(
        &["print"],
        &[
            "print $file|$page|$text|it? uit|out",
            "print $page|$text|it",
            "druk $file|$page|$text|it? af",
            "$file|$page|$text? afdrukken|printen|uitprinten",
            "send|stuur $file|$page|$text|it? to|naar printer",
        ],
    ),
    s(&["import"], &["importeer $file?", "$file? importeren", "import $file"]),
    s(
        &["present"],
        &[
            "$show $file|it? als|as presentatie|presentation|slides|slideshow",
            "presenteer|presenteren $file|it?",
            "$make|geef|open presentatie|presentation|slideshow|diavoorstelling",
            "presentatie|diavoorstelling starten|beginnen|geven",
            "present $file|it",
            "presentatiemodus|presentation mode?",
        ],
    ),
    s(
        &["export pdf"],
        &[
            "exporteer|export|save|bewaar $file|it? $to pdf",
            "exporteer|export pdf",
            "sla $file|it? op $to pdf",
            "sla $file|it? $to pdf op",
            "$file? $to pdf opslaan|bewaren|exporteren",
            "exporteren|opslaan $to? pdf",
            "$make $file|it? pdf $file? $of|from? $file|it?",
            "convert|turn $file|it? $to pdf",
        ],
    ),
    s(
        &["export word document"],
        &[
            "exporteer|export|save|bewaar $file|it? $to word file|document|bestand?",
            "sla $file|it? op $to word document|bestand?",
            "sla $file|it? $to word document|bestand? op",
            "$file? $to word document|bestand? opslaan|bewaren|exporteren",
            "exporteren|opslaan $to word",
            "$make word $file $of|from? it?",
            "convert|turn $file|it? $to word",
        ],
    ),
    s(&["export markdown"], &["exporteer|export|save|bewaar $file|it? $to markdown", "sla $file|it? op? $to markdown op?", "$file? $to markdown opslaan|exporteren"]),
    s(
        &["export web page html"],
        &["exporteer|export|save|bewaar $file|it? $to html|webpagina|website|web page|pagina?", "sla $file|it? op? $to html|webpagina op?", "$file? $to html|webpagina opslaan|exporteren"],
    ),
    s(&["export opendocument text"], &["exporteer|export|save|bewaar|$make $file|it? $to? odt|opendocument|libreoffice text|tekst|$file?", "sla $file|it? op? $to odt|opendocument|libreoffice op?"]),
    s(&["export rich text rtf"], &["exporteer|export|save|bewaar $file|it? $to rtf|rich text?", "sla $file|it? op? $to rtf op?"]),
    s(
        &["revert to saved"],
        &[
            "$go terug|back $to $last|laatst? opgeslagen|bewaarde|saved versie|version|$file?",
            "herstel|revert $to? opgeslagen|laatste|saved|last saved|opgeslagen? versie|version",
            "opgeslagen|laatste versie herstellen|terugzetten",
            "gooi $my? wijzigingen weg",
            "discard|revert $my|all? changes",
        ],
    ),
    s(&["preferences"], &["open? instellingen|voorkeuren|settings|preferences", "open? app|programma instellingen|voorkeuren|settings|preferences", "instellingen|voorkeuren $of app|programma"]),
    s(
        &["keyboard shortcuts"],
        &[
            "$show|welke sneltoetsen|toetscombinaties|shortcuts|hotkeys|keyboard shortcuts?",
            "$show all? keyboard|shortcut shortcuts|keys",
            "shortcut keys",
            "laat sneltoetsen|toetscombinaties zien",
            "sneltoetsen|toetscombinaties|shortcuts tonen|bekijken?",
        ],
    ),
    // Editing. (“Stap terug” goes back where there is something to go back
    // to, and else undoes.)
    s(
        &["go back", "back"],
        &[
            "terug|back",
            "$go terug|back",
            "$go? stap|step terug|back",
            "$go? terug|back $to waar|where ik|i was",
            "teruggaan",
            "$go? terug|back? $to? $prev $dir|$page|location|locatie|plek|place|one?",
        ],
    ),
    s(
        &["undo"],
        &[
            "ongedaan maken",
            "maak it ongedaan",
            "maak|draai ongedaan|terug",
            "take|undo|reverse back? $prev|last action|change|step|edit back?",
            "$prev|laatste actie|wijziging|stap|bewerking terugdraaien|ongedaan maken?",
            "draai $prev|laatste actie|wijziging|stap|bewerking terug",
            "$prev|laatste actie|wijziging|stap|bewerking ongedaan maken",
            "maak $prev|laatste actie|wijziging|stap|bewerking ongedaan",
            "undo $my? $prev|last action|change|step|edit|thing",
            "undo it",
            "stap|step terug|back",
        ],
    ),
    s(&["redo"], &["opnieuw doen|uitvoeren", "redo it|$my? $prev|last? action|change|step|edit?", "$prev|laatste actie|wijziging|stap opnieuw doen|uitvoeren"]),
    s(&["cut"], &["knip $thing? uit|eruit|weg?", "$thing? knippen|uitknippen", "cut", "cut $thing out?", "cut out $thing?"]),
    s(
        &["copy"],
        &[
            "kopieer|kopiëer|copy $thing|uitkomst|antwoord|resultaat|result|answer",
            "kopieer|kopiëer|copy",
            "kopieer|copy wat|what ik|i geselecteerd|selected heb|have?",
            "$thing|uitkomst|antwoord|resultaat? kopiëren|kopieren",
        ],
    ),
    s(
        &["paste"],
        &[
            "plak $thing|klembord|clipboard? in|hier|here?",
            "$thing|klembord|clipboard|hier? plakken",
            "paste $thing|clipboard here|in?",
            "paste here|in",
            "paste from clipboard",
            "plak $of klembord",
            "plak wat ik gekopieerd heb",
            "zet neer wat ik gekopieerd heb",
            "plak|paste $thing|number|getal|nummer in $dir|$file|$text?",
            "paste",
            "put|paste copied $thing|stuff? in?",
            "paste what i copied",
        ],
    ),
    s(&["clear"], &["wis|verwijder|delete|remove|clear selection|selectie", "selectie wissen|verwijderen", "wis|verwijder|delete|remove selected|geselecteerde text|tekst"]),
    s(
        &["clear scrollback"],
        &[
            "wis|clear|leeg|erase scrollback|uitvoer|output|geschiedenis|history|buffer|scherm|screen|terminal",
            "maak scherm|terminal|scrollback|geschiedenis|buffer|uitvoer leeg",
            "scherm|terminal|scrollback|geschiedenis|buffer|uitvoer wissen|leegmaken|legen",
            "clear terminal|scrollback|screen output|history|buffer",
        ],
    ),
    s(
        &["select all"],
        &[
            "selecteer|markeer alles|allemaal",
            "selecteer|markeer|select|highlight all|alle|hele|heel|whole|entire|everything|gehele $of? $thing",
            "alles|allemaal selecteren|markeren",
            "alle|hele|gehele $thing selecteren|markeren",
            "select|highlight|selecteer everything|all|alles in? here|hier|it?",
            "select all? $of it|them",
        ],
    ),
    s(
        &["invert selection"],
        &[
            "keer|draai selectie om",
            "selectie omkeren|omdraaien|inverteren",
            "inverteer|omkeren selectie",
            "invert|reverse|flip|swap selection|selected? files|items?",
            "selecteer|select rest|others|andere|overige|other files|bestanden|items|ones?",
        ],
    ),
    s(&["replace"], &["zoek|zoeken|find|search en|and vervang|vervangen|replace", "vervang|replace $text|something|iets|text|tekst", "$text|iets? vervangen", "$text zoeken en vervangen"]),
    s(
        &["find again", "find next"],
        &[
            "zoek|zoeken|vind|find|search volgende|verder|opnieuw|nogmaals|again|next one?",
            "$go? $to? $next match|result|zoekresultaat|resultaat|treffer|hit",
            "$next match|result|zoekresultaat|resultaat|treffer|hit? zoeken|vinden",
            "keep searching|looking",
        ],
    ),
    s(
        &["find previous"],
        &[
            "zoek|zoeken|vind|find|search $prev one?",
            "$go? back|terug? $to? $prev match|result|zoekresultaat|resultaat|treffer|hit",
            "$prev match|result|zoekresultaat|resultaat|treffer|hit? zoeken|vinden",
        ],
    ),
    s(
        &["find"],
        &[
            "zoek|zoeken|search",
            "zoek|find|search iets|something|$text|$file|$dir in|hier|here? $file|$dir|$text|$page?",
            "zoek|search in|hier|here $file|$dir|$text|$page|it?",
            "iets|$text? zoeken in|hier? $file|$dir|$text|$page?",
            "$file|$dir|$text|iets zoeken|vinden|opzoeken",
            "open search|zoeken|zoekbalk|zoekvenster|zoekfunctie",
            "find $file|something|$text",
            "search bar|box|field",
            "search|doorzoek|zoek in? output|uitvoer|terminal|scrollback|$file|$text|$page",
            "search|look for? $file|something|$text",
        ],
    ),
    s(&["insert picture"], &["voeg|plaats|zet $new? $picture hier? in|toe|neer?", "$picture invoegen|toevoegen|plaatsen", "insert|add|put|place $new? $picture here|in?", "voeg hier $picture in|toe"]),
    s(&["picture size larger"], &["maak|make $picture bit|beetje|wat? $bigger", "$picture $bigger maken?", "vergroot|enlarge $picture", "$picture vergroten"]),
    s(&["picture size smaller"], &["maak|make $picture bit|beetje|wat? $smaller", "$picture $smaller maken?", "verklein|shrink $picture", "$picture verkleinen"]),
    s(
        &["picture size fit page width"],
        &[
            "fit|make|maak|pas $picture $to? paginabreedte|page|full width?",
            "make|maak $picture as|zo? wide|breed as|als $page|$text",
            "$picture $to|over? hele? paginabreedte|breedte passend? maken?",
            "pas $picture aan aan? paginabreedte|pagina",
            "$picture paginabreed maken?",
            "maak $picture zo|even breed als pagina",
        ],
    ),
    // Text. (“Bolt” is how the speech model wrote a “bold”. “Vet!” said to
    // someone is only “cool!”, so that needs a selection too.)
    s(&["bold"], &["vetgedrukt", "dikgedrukt", "bold text|letters", "vette tekst|letters"]),
    s(&["italic"], &["cursief", "schuin", "schuingedrukt", "italics", "cursieve|schuine tekst|letters"]),
    s(&["strikeout", "strikethrough"], &["doorhalen", "doorstrepen", "doorgestreept", "strikethrough", "strikeout", "strike through|out"]),
    s(&["underline"], &["onderstrepen", "onderstreept", "underlined"]),
    on_selection(
        &["bold"],
        &[
            "vet",
            "make|maak|zet|put geselecteerde|selected? $it|$text? in? vet|bold|bolt|vetgedrukt|dikgedrukt",
            "geselecteerde? $it|$text? vet|vetgedrukt|dikgedrukt maken|zetten",
            "bold $it|$text",
            "$it|$text? moet|must vet|vetgedrukt|dikgedrukt",
        ],
    ),
    on_selection(
        &["italic"],
        &[
            "make|maak|zet|put geselecteerde|selected? $it|$text? in? cursief|schuin|schuingedrukt|italic|italics",
            "geselecteerde? $it|$text? cursief|schuin|schuingedrukt maken|zetten",
            "italicize|italicise $it|$text?",
            "$it|$text? moet|must cursief|schuin|schuingedrukt",
        ],
    ),
    on_selection(
        &["strikeout", "strikethrough"],
        &["streep|haal|strike|cross $it|$text? door|through|out", "strike|cross through|out $it|$text?", "$it|$text doorhalen|doorstrepen", "make|maak $it|$text? doorgestreept|strikethrough"],
    ),
    on_selection(&["underline"], &["onderstreep|underline $it|$text?", "$it|$text onderstrepen", "make|maak $it|$text? onderstreept|underlined"]),
    on_selection(&["code"], &["make|maak|zet $it|$text? in|als|as? code", "$it|$text? als code opmaken", "format $it|$text? as code"]),
    s(&["link"], &["$make|voeg $new? link|hyperlink aan|toe|in|here|hier?", "voeg hier link|hyperlink in|toe", "link|hyperlink toevoegen|invoegen|maken", "$make $it|$text? link|hyperlink|weblink"]),
    s(
        &["body"],
        &[
            "$make? $it|$text? $to|van|weer? weer? gewone|gewoon|normale|normal|regular|standaard text|tekst|paragraph|alinea",
            "maak hier weer? gewone|normale tekst van",
            "$go? back|terug $to gewone|normale|normal|regular text|tekst",
            "gewone|normale tekst maken",
        ],
    ),
    s(
        &["heading 1"],
        &[
            "$make? $it|$text? $to|van? kop|kopje|heading|header level|niveau|nummer|number? 1|one|één|eén",
            "$make? $it|$text? level|niveau 1|one|één|eén kop|heading|header",
            "$make $it|$text? $to|van? kop|kopje|heading|header|titel|title",
            "$make $it|$text? top|hoofd|main? level? heading|kop|title|titel|hoofdkop",
        ],
    ),
    s(&["heading 2"], &["$make? $it|$text? $to|van? kop|kopje|heading|header level|niveau|nummer|number? 2|two|twee", "$make? $it|$text? level|niveau 2|two|twee kop|heading|header"]),
    s(&["heading 3"], &["$make? $it|$text? $to|van? kop|kopje|heading|header level|niveau|nummer|number? 3|three|drie", "$make? $it|$text? level|niveau 3|three|drie kop|heading|header"]),
    s(&["heading 4"], &["$make? $it|$text? $to|van? kop|kopje|heading|header level|niveau|nummer|number? 4|four|vier", "$make? $it|$text? level|niveau 4|four|vier kop|heading|header"]),
    s(&["heading 5"], &["$make? $it|$text? $to|van? kop|kopje|heading|header level|niveau|nummer|number? 5|five|vijf", "$make? $it|$text? level|niveau 5|five|vijf kop|heading|header"]),
    s(&["heading 6"], &["$make? $it|$text? $to|van? kop|kopje|heading|header level|niveau|nummer|number? 6|six|zes", "$make? $it|$text? level|niveau 6|six|zes kop|heading|header"]),
    s(
        &["quote"],
        &[
            "$make? $it|$text? $to|van? citaat|blockquote|quotation|block quote?",
            "maak hier|er citaat|quote van",
            "$make $it|$text? $to? quote",
            "citaat maken|invoegen|toevoegen",
            "voeg citaat toe|in",
        ],
    ),
    s(
        &["bulleted list"],
        &[
            "$make? $it|$text? $to? $new? opsomming|opsommingslijst|puntenlijst|bulletlijst|bullets|puntsgewijze lijst?",
            "$make|turn|zet $it|$text? $to? bullet|bulleted|bullets $list|points|punten?",
            "give? bullet|bulleted $list|points",
            "zet|put bolletjes|puntjes|bullets voor|in|before|front?",
            "$make? $list|opsomming met punten|bolletjes|puntjes|streepjes|bullets|opsommingstekens",
            "maak hier|er opsomming|puntenlijst|bulletlijst|lijst van",
            "opsomming|opsommingslijst|puntenlijst|bulletlijst maken|beginnen|starten|invoegen",
            "voeg opsomming|puntenlijst toe|in",
        ],
    ),
    s(
        &["numbered list"],
        &[
            "$make|turn|zet $it|$text? $to? $new? genummerde|genummerd|numbered|ordered|nummered $list|opsomming",
            "genummerde|genummerd|numbered|ordered $list|opsomming maken|beginnen|starten|invoegen?",
            "maak hier|er genummerde lijst|opsomming van",
            "$make? $list met nummers|cijfers",
            "$make? $list with numbers",
            "voeg genummerde lijst|opsomming toe|in",
            "nummer|number $it|regels|lines|punten|items",
        ],
    ),
    s(
        &["task list"],
        &[
            "$make|turn|zet $it|$text? $to? $new? checklist|takenlijst|afvinklijst|actielijst|checklijst|takenlijstje|afvinklijstje|checklistje|todolijst|todolijstje",
            "$make|turn|zet $it|$text? $to? $new? task|todo|taken|check $list",
            "$make|turn $it|$text? $to? $new? to do $list",
            "takenlijst|checklist|afvinklijst|actielijst maken|beginnen|starten|invoegen|toevoegen",
            "maak hier|er takenlijst|checklist|afvinklijst van",
            "voeg takenlijst|checklist|afvinklijst toe|in",
            "$list met|with vinkjes|checkboxes|selectievakjes",
            "$make $list met|with vinkjes|checkboxes|selectievakjes",
        ],
    ),
    // What shows.
    s(
        &["refresh", "reload"],
        &[
            "vernieuw|ververs|herlaad|reload|refresh $dir|$page|$list|$window|$file|view|weergave|inhoud|it?",
            "$dir|$page|$list|$window|weergave|inhoud? vernieuwen|verversen|herladen",
            "update|laad $dir|$page|$list|view opnieuw?",
        ],
    ),
    s(
        &["bigger text", "zoom in"],
        &[
            "$make? $text|letters|font|lettertype|lettergrootte|it? bit|beetje|wat? $bigger maken|zetten?",
            "$make|give? $bigger $text|letters|font|lettertype|lettergrootte",
            "vergroot|increase|enlarge $text|letters|font|lettertype|lettergrootte|tekstgrootte size?",
            "$text|letters|font|lettertype|lettergrootte|tekstgrootte vergroten",
            "zoom in|inzoomen",
            "inzoomen",
        ],
    ),
    s(
        &["smaller text", "zoom out"],
        &[
            "$make? $text|letters|font|lettertype|lettergrootte|it? bit|beetje|wat? $smaller maken|zetten?",
            "$make|give? $smaller $text|letters|font|lettertype|lettergrootte",
            "verklein|decrease|reduce|shrink $text|letters|font|lettertype|lettergrootte|tekstgrootte size?",
            "$text|letters|font|lettertype|lettergrootte|tekstgrootte verkleinen",
            "zoom out|uit|uitzoomen",
            "uitzoomen",
        ],
    ),
    s(
        &["default text size", "actual size"],
        &[
            "reset|herstel text|font|tekstgrootte|lettergrootte|zoom|tekst|letters size?",
            "$go? terug|back? $to? normale|standaard|gewone|oorspronkelijke|normal|default|original|regular tekstgrootte|lettergrootte|grootte|size|text|font size?",
            "$make|zet $text|letters|font|tekstgrootte|lettergrootte? weer|back|terug? $to? normale|standaard|gewone|normaal|normal|default|original|regular tekstgrootte|lettergrootte|grootte|size? again|terug?",
            "tekstgrootte|lettergrootte herstellen|resetten",
        ],
    ),
    s(
        &["list view"],
        &[
            "$show|weergeven $file|alles|everything|it? $to $list",
            "$list weergave|view|mode",
            "lijstweergave",
            "$go|switch|schakel over? $to? lijstweergave|lijst|list view|weergave?",
            "zet $file|it|weergave|view? $to? lijstweergave",
            "laat $file|it|alles? als lijst zien",
            "$file|alles? als lijst weergeven|tonen|bekijken",
            "als lijst",
        ],
    ),
    s(
        &["mini icon view"],
        &[
            "$show|use|gebruik $file|it? $to? mini|kleine|small|tiny icons|iconen|icoontjes|pictogrammen",
            "mini|kleine|small|tiny icons|iconen|icoontjes|pictogrammen weergave|view?",
            "laat $file|it|alles? als mini|kleine iconen|icoontjes|pictogrammen zien",
            "$go|switch|schakel $to mini|kleine|small|tiny icons|iconen|icoontjes|pictogrammen",
            "$file|alles? als kleine iconen|icoontjes|pictogrammen weergeven|tonen",
        ],
    ),
    s(
        &["icon view"],
        &[
            "$show|use|gebruik? grote|big|large icons|iconen|icoontjes|pictogrammen",
            "$show|weergeven $file|alles|everything|it? $to icons|iconen|icoontjes|pictogrammen",
            "icons|iconen|icoontjes|pictogrammen weergave|view|mode?",
            "pictogramweergave|icoonweergave|iconenweergave",
            "$go|switch|schakel|zet $file|it|weergave|view? over? $to? icons|iconen|icoontjes|pictogrammen|pictogramweergave|iconenweergave|icoonweergave",
            "laat $file|it|alles? als iconen|icoontjes|pictogrammen zien",
            "$file|alles? als iconen|icoontjes|pictogrammen weergeven|tonen|bekijken",
        ],
    ),
    s(
        &["column view"],
        &[
            "$show|weergeven $file|alles|everything|it? $to columns|kolommen",
            "columns|kolommen weergave|view|mode?",
            "kolomweergave|kolommenweergave",
            "$go|switch|schakel|zet $file|it|weergave|view? over? $to? columns|kolommen|kolomweergave|column|kolommenweergave view?",
            "laat $file|it|alles? $to kolommen zien",
            "$file|alles? $to kolommen weergeven|tonen|bekijken",
        ],
    ),
    s(
        &["sort by name"],
        &[
            "$sort $file|alles|everything|it|them? $by naam|name|alphabet|alfabet",
            "$sort $file|alles|everything|it|them? alphabetically|alfabetisch",
            "put|zet $file|it? in|op alphabetical|alphabetic|alfabetische order|volgorde",
            "$by naam|alfabet sorteren|ordenen",
            "$file|alles? $by naam|alfabet sorteren|ordenen",
            "$file|alles? alfabetisch sorteren|ordenen",
            "zet $file|alles|it? $by alfabet|naam|alfabetische volgorde?",
        ],
    ),
    s(
        &["sort by size"],
        &[
            "$sort $file|alles|everything|it|them? $by grootte|size|omvang|bestandsgrootte",
            "$sort $file|alles|everything|it|them? $by file size",
            "$file|alles? $by grootte|omvang sorteren|ordenen",
            "zet $file|alles|it? $by grootte",
            "zet|put? biggest|largest|grootste $file? first|eerst|bovenaan|top",
        ],
    ),
    s(
        &["sort by modified"],
        &[
            "$sort $file|alles|everything|it|them? $by datum|date|wijzigingsdatum|modified|time|tijd|modification|modificatiedatum modified|date?",
            "$sort $file|alles|everything|it|them? $by when it|they|$file were|was? last? changed|modified|edited",
            "$sort $file|alles|everything|it|them? $by laatst|last gewijzigd|modified|changed",
            "$file|alles? $by datum|wijzigingsdatum sorteren|ordenen",
            "zet $file|alles|it? $by datum|wijzigingsdatum",
            "zet|put? newest|nieuwste|latest|recentste $file? first|eerst|bovenaan|top",
        ],
    ),
    s(
        &["sort by kind"],
        &[
            "$sort $file|alles|everything|it|them? $by soort|type|kind|bestandstype",
            "$sort $file|alles|everything|it|them? $by file type|kind",
            "$file|alles? $by soort|type|bestandstype sorteren|ordenen",
            "zet $file|alles|it? $by soort|type",
        ],
    ),
    s(&["page view"], &["$go|switch $to page layout|view", "$show $file|it? $to|per page|pagina|pages|paginas", "paginaweergave|afdrukweergave|printweergave", "print|page layout|view"]),
    s(
        &["header and footer"],
        &[
            "$show|$change|$make|voeg? kop|koptekst|kopteksten en voettekst|voetteksten toe|in|aan|instellen|bewerken|aanpassen?",
            "$change|$make|$show|set? header|headers and|en footer|footers",
            "margins",
            "marges instellen|aanpassen?",
            "$change marges|margins aan?",
        ],
    ),
    // Tracker's files and places.
    s(
        &["move to trash"],
        &[
            "gooi|doe|zet|verplaats|breng $thing? $to prullenbak|prullenmand|vuilnisbak",
            "gooi $thing? weg",
            "verwijder|delete|remove|trash|bin|wis $thing|selected|geselecteerde $file?",
            "verwijder|delete|remove",
            "$thing verwijderen|weggooien|wissen",
            "verwijderen|weggooien",
            "$thing? $to prullenbak|prullenmand gooien|verplaatsen|doen|zetten",
            "throw|toss $thing? away|out",
            "$to prullenbak|prullenmand ermee",
            "throw away $thing",
            "put|move|throw|send $thing $to trash|bin",
            "move $to bin",
        ],
    ),
    s(&["delete", "delete selection"], &["verwijder $thing?", "$thing? verwijderen", "delete|remove $thing"]),
    s(&["empty trash"], &["leeg prullenbak|prullenmand", "prullenbak|prullenmand legen|leegmaken", "maak prullenbak|prullenmand leeg", "empty bin"]),
    s(
        &["duplicate"],
        &[
            "dupliceer $thing?",
            "$thing? dupliceren",
            "maak|make kopie|copy|duplicaat|duplicate $of? $thing|hiervan|ervan?",
            "maak hier|er kopie|kopietje|duplicaat van",
            "kopie|kopietje maken van? $thing|hiervan?",
            "duplicate|dupliceer $thing?",
        ],
    ),
    s(
        &["rename tab"],
        &[
            "hernoem $tab",
            "$tab hernoemen",
            "$change $name $of? $tab aan?",
            "$name $of $tab wijzigen|veranderen|aanpassen",
            "geef|give $tab $new|different $name",
            "$tab $new|different $name geven",
            "change|rename $tab $name?",
        ],
    ),
    s(
        &["edit name", "rename"],
        &[
            "hernoem|rename $thing?",
            "$thing? hernoemen",
            "$change $name $of? $thing? aan?",
            "$name $of? $thing? wijzigen|veranderen|aanpassen",
            "$change $file|$dir $name",
            "geef|give $thing? $new|different $name",
            "$thing? $new|different $name geven",
            "bestandsnaam wijzigen|veranderen|aanpassen",
            "wijzig|verander bestandsnaam",
        ],
    ),
    s(
        &["get info"],
        &[
            "$show info|informatie|eigenschappen|details|properties|information $of|over|about|on|for? $thing|hierover?",
            "$show $file|$dir info|informatie|details|properties|information",
            "info|informatie|eigenschappen|properties|details $of|over|about? $thing? tonen|bekijken|opvragen?",
            "$file|$dir info|informatie|details|properties|eigenschappen",
            "laat info|informatie|eigenschappen|details $of|over? $thing? zien",
            "meer|more info|informatie $of|over|about? $thing|hierover?",
            "get|give me? info|information|details $of|about|on? $thing?",
        ],
    ),
    s(
        &["quick look"],
        &[
            "$show voorbeeld|voorvertoning|preview|voorproefje $of? $thing?",
            "preview $thing?",
            "voorbeeld|voorvertoning $of? $thing? tonen|bekijken|openen?",
            "laat voorbeeld|voorvertoning $of? $thing? zien",
            "$thing? snel|kort bekijken",
            "bekijk $thing? snel|kort",
            "take|have? quick look $to|at? $thing?",
            "$show|give? quick|snelle|snel preview|voorbeeld|voorvertoning $of? $thing?",
            "peek $to|at? $thing?",
        ],
    ),
    s(
        &["create link"],
        &[
            "$make symbolische|symbolic|symlink? link|snelkoppeling|verwijzing|shortcut|alias|koppeling|symlink $to|for|voor|of|van? $thing?",
            "link|snelkoppeling|verwijzing|alias maken",
            "maak hier|er link|snelkoppeling|verwijzing|alias naar|van|voor",
        ],
    ),
    s(
        &["open in terminal"], // (“Open terminal” is Terminal itself.)
        &[
            "open $dir|it|hier|here $to? terminal hier|here?",
            "open $to? terminal hier|here",
            "open $to terminal",
            "$dir|hier $to? terminal openen",
            "terminal hier|here openen?",
            "terminal $to|in $dir openen?",
            "open terminal $to|in|at $dir",
            "$show $dir $to terminal",
        ],
    ),
    s(
        &["open in tracker"],
        &[
            "$show $thing? $to my? $dir",
            "$show $thing? $to tracker|bestandsbeheer|bestandsbeheerder|verkenner|files|finder|file manager?",
            "laat $thing? $to tracker|bestandsbeheer|verkenner zien",
            "$thing? $to tracker|bestandsbeheer|verkenner tonen|openen",
        ],
    ),
    s(
        &["open parent", "enclosing folder"],
        &[
            "$go? 1|one|één|eén|$dir|niveau|level? $dir|niveau|level? up|omhoog|hoger",
            "$go up 1|one? $dir|level?",
            "up 1|one $dir|level",
            "$go|open|show? $to? parent|bovenliggende|enclosing|containing|hogere $dir?",
            "$go $to $dir erboven|boven|above|up",
            "$dir erboven|hierboven openen?",
            "bovenliggende|hogere map openen|tonen",
        ],
    ),
    s(&["go forward"], &["vooruit", "$go vooruit|verder", "vooruitgaan", "$go? vooruit|forward? $to? $next $dir|$page|location|locatie|one?", "$go forward again?"]),
    s(&["go home"], &["$go|open|show|toon $to? $my? home|thuismap|homemap|thuis|gebruikersmap|persoonlijke $dir?", "$my? thuismap|homemap openen?", "thuismap|homemap"]),
    s(
        &["go documents"],
        &["$go|open|show $to? $dir met|with $my? documenten|documents", "$go|open|show|toon $to? $my? documenten|documents $dir?", "$my? documenten openen?", "laat $my? documenten zien"],
    ),
    s(
        &["go downloads"],
        &["$go|open|show $to? $dir met|with $my? downloads", "$go|open|show|toon $to? $my? downloads|download|gedownloade $dir|bestanden?", "$my? downloads openen?", "laat $my? downloads zien"],
    ),
    s(
        &["go pictures"],
        &[
            "$go|open|show $to? $dir met|with $my? afbeeldingen|fotos|plaatjes|photos|images|pictures",
            "$go|open|show|toon $to? $my? afbeeldingen|fotos|plaatjes|photos|images|pictures $dir?",
            "$my? afbeeldingen|fotos openen?",
            "laat $my? afbeeldingen|fotos zien",
        ],
    ),
    s(&["go music"], &["$go|open|show $to? $dir met|with $my? muziek|music", "$go|open|show|toon $to? $my? muziek|music $dir?", "$my? muziek openen?", "laat $my? muziek zien"]),
    s(
        &["go videos"],
        &[
            "$go|open|show $to? $dir met|with $my? videos|films|filmpjes",
            "$go|open|show|toon $to? $my? videos|films|filmpjes|movies $dir?",
            "$my? videos|films|filmpjes openen?",
            "laat $my? videos|films zien",
        ],
    ),
    s(&["go desktop"], &["$go|open|show|toon $to? $my? bureaublad|desktop $dir?", "$my? bureaublad openen?", "laat $my? bureaublad zien"]),
    s(
        &["go trash"],
        &[
            "$go|open|show|toon $to prullenbak|prullenmand|bin|trash",
            "open|show|toon prullenbak|prullenmand|bin|trash",
            "prullenbak|prullenmand openen?",
            "laat prullenbak zien",
            "look in|at trash|bin",
        ],
    ),
    s(&["go system"], &["$go|open|show|toon $to? systeem|systeemmap|hoofdmap|root|rootmap $dir?", "systeemmap|hoofdmap openen?"]),
    // Tabs.
    s(&["next tab"], &["$go|switch|open|show|wissel? $to? $next $tab", "$next $tab openen|tonen", "$tab verder|naar? rechts|vooruit", "$go $tab verder|right|over", "$go forward 1|one|één? $tab"]),
    s(
        &["previous tab"],
        &[
            "$go|switch|open|show|wissel? $to? $prev $tab",
            "$prev $tab openen|tonen",
            "$tab terug|naar? links",
            "$go back|terug 1|one|een|één? $tab",
            "$go back? $tab back|terug|left",
            "$go $tab terug|back",
        ],
    ),
    s(
        &["move tab to new window"],
        &[
            "verplaats|zet|open|haal|move|put|pop $tab $to|out|los? $to|its|zijn? $new|own|eigen|apart|separate $window",
            "maak|haal|trek $tab los",
            "$tab $to $new|eigen|apart $window zetten|openen|verplaatsen",
            "detach $tab",
            "$tab losmaken|loshalen",
            "$make $new $window $of|from|for $tab",
        ],
    ),
    s(
        &["tile all tabs"],
        &[
            "$show all|alle tabs|tabbladen|tabblad naast|side|tegelijk|next|together elkaar|by|to? side|other|each? other?",
            "alle? tabs|tabbladen naast elkaar|tegelijk zetten|tonen?",
            "zet alle? tabs|tabbladen naast elkaar",
            "tile tabs",
            "tabs|tabbladen tegelen",
            "put all? tabs side by side",
        ],
    ),
    // Mail.
    s(&["reply to all", "reply all"], &["beantwoord|antwoord allen|iedereen|allemaal", "allen|iedereen beantwoorden|antwoorden", "reply $to? everyone|everybody|all", "answer everyone|all"]),
    s(
        &["reply"],
        &[
            "beantwoord|answer mail|email|mailtje|bericht|message|it?",
            "mail|email|mailtje|bericht beantwoorden",
            "antwoord|antwoorden|beantwoorden|reageer|reageren op? mail|email|bericht|it?",
            "reply $to mail|email|message|it|him|her|them",
            "write|schrijf|$make reply|antwoord",
        ],
    ),
    s(&["send"], &["verstuur|verzend|stuur mail|email|mailtje|bericht|it? weg|nu?", "mail|email|mailtje|bericht? versturen|verzenden", "send mail|email|message|it off?"]),
    s(&["archive"], &["archiveer mail|email|bericht|it?", "mail|email|bericht? archiveren", "archive mail|email|message|it"]),
    // DeskCalc.
    s(
        &["scientific keypad"],
        &[
            "$show|switch|$go|gebruik|use|zet|schakel $to|over? $to? scientific|wetenschappelijke|wetenschappelijk toetsen|toetsenbord|knoppen|rekenmachine|modus|weergave|stand|mode|calculator|keys|keyboard|buttons|keypad|view? aan?",
            "scientific|wetenschappelijke|wetenschappelijk toetsen|toetsenbord|knoppen|rekenmachine|modus|weergave|stand|mode|calculator|keys|keyboard|buttons?",
            "wetenschappelijke toetsen|knoppen tonen",
        ],
    ),
    s(
        &["basic keypad"],
        &[
            "$show|switch|$go|gebruik|use|zet|schakel terug|back|over? $to? basic|simple|standard|normal|gewone|eenvoudige|simpele|normale|standaard|basis toetsen|toetsenbord|knoppen|rekenmachine|modus|weergave|stand|mode|calculator|keys|keyboard|buttons|keypad|view",
            "basic|simple|standard|normal|gewone|eenvoudige|simpele|normale|standaard|basis toetsen|toetsenbord|knoppen|rekenmachine|modus|weergave|stand|mode|calculator|keys|keyboard|buttons",
        ],
    ),
    s(
        &["no keypad"],
        &[
            "verberg|hide number|cijfer? toetsen|toetsenbord|knoppen|keypad|keys|keyboard|buttons|cijfertoetsen|cijfers",
            "toetsen|toetsenbord|knoppen verbergen|weg",
            "geen|zonder|without|no toetsen|toetsenbord|knoppen|keys|keyboard|buttons",
            "haal toetsen|toetsenbord|knoppen weg",
        ],
    ),
    s(&["degrees"], &["graden", "$go|switch|reken|calculate|werk|work|use|gebruik|zet|schakel|set it|rekenmachine|calculator|over? $to? graden|degrees", "graden gebruiken", "$to graden rekenen"]),
    s(
        &["radians"],
        &["radialen", "$go|switch|reken|calculate|werk|work|use|gebruik|zet|schakel|set it|rekenmachine|calculator|over? $to? radialen|radians|radiaal", "radialen gebruiken", "$to radialen rekenen"],
    ),
];

/// To the start or the end of what is in front, in words as a [`Saying`]'s.
const TO_END: &[&str] = &[
    "$go helemaal? to|naar? very|helemaal? $end $of? $whole?",
    "scroll|scrol|scrollen helemaal? to|naar $end $of? $whole?",
    "scroll|scrol|$go helemaal|all naar|way? beneden|onder|onderen|down",
    "naar $end|beneden scrollen",
];
const TO_BEGIN: &[&str] = &[
    "$go helemaal? to|naar? very|helemaal? $begin $of? $whole?",
    "scroll|scrol|scrollen helemaal|back|terug? to|naar $begin $of? $whole?",
    "scroll|scrol|$go helemaal|all naar|way? boven|up",
    "naar $begin scrollen",
];
/// Words for files, which a command in the Edit menu is about only in a
/// file manager: in a text, “kopieer het bestand” isn't Copy.
const FILES: &[&str] = &["file", "files", "bestand", "bestanden", "folder", "folders", "map", "mappen", "mapje", "item", "items"];
const EDITS: &[&str] = &["cut", "copy", "paste", "clear", "select all", "invert selection"];

/// What can be put on and off, and what it is called: “zet regelnummers
/// aan”, “hide the toolbars”.
const SWITCHES: &[(&[&str], &[&str])] = &[
    (
        &["wrap lines"],
        &[
            "regelafbreking|regelterugloop|tekstterugloop|terugloop|woordterugloop|wrapping",
            "line|word|text wrap|wrapping",
            "automatische regelafbreking|terugloop",
            "regels afbreken",
            "wrap text|words|lines",
        ],
    ),
    (&["line numbers"], &["regelnummers|regelnummering|lijnnummers", "line numbers|numbering"]),
    (&["show ruler"], &["liniaal|ruler"]),
    (&["show toolbars", "show toolbar"], &["werkbalk|werkbalken|toolbar|toolbars|knoppenbalk|gereedschapsbalk|gereedschapsbalken", "tool bars|bar"]),
    (&["show source"], &["bron|broncode|source|opmaakcodes", "raw|ruwe source|bron|broncode|code|tekst|text|markdown", "source|markdown code"]),
    (&["page view"], &["paginaweergave", "page view"]),
    (&["check spelling while typing"], &["spellingcontrole|spellingscontrole|spelling|spellcheck|spellchecker|spellchecking", "spell|spelling check|checker|checking", "check spelling"]),
    (&["show hidden files"], &["verborgen|hidden|onzichtbare|invisible bestanden|files|mappen|folders|items|bestand"]),
    (&["show navigator"], &["navigator|navigatiebalk|navigatie", "navigation bar?"]),
    (&["show sidebar"], &["zijbalk|sidebar", "side bar"]),
];

/// What says to put something on (or show it) or off (or hide it), and
/// where in the words it stands.
const ON_FIRST: &[&str] = &["show", "toon", "enable", "activate", "activeer", "display"];
const OFF_FIRST: &[&str] = &["hide", "verberg", "disable", "deactivate", "deactiveer", "remove"];
const TURNS: &[&str] = &["zet", "schakel", "turn", "switch", "doe", "put", "laat"];
const ON: &[&str] = &["on", "aan", "in", "zien"];
const OFF: &[&str] = &["off", "uit"];
const ON_LAST: &[&str] = &["on", "aan", "aanzetten", "aandoen", "inschakelen", "tonen", "weergeven", "activeren"];
const OFF_LAST: &[&str] = &["off", "uit", "uitzetten", "uitdoen", "uitschakelen", "verbergen", "deactiveren"];

/// What is to be put on (true) or off: “turn off the light”, “doe het licht
/// uit” and “licht uit” are light and false. Showing and hiding is for what
/// is on the screen. Words as the fast path has them.
pub fn put_on_or_off(said: &[String]) -> Option<(bool, Vec<&str>)> {
    let said: Vec<&str> = said.iter().map(String::as_str).collect();
    let said = &said[wish(&said)..];
    let (first, last) = (*said.first()?, *said.last()?);
    let shows = ["show", "toon", "display", "laat", "hide", "verberg", "remove"].contains(&first) || ["tonen", "weergeven", "verbergen", "zien"].contains(&last);
    // (“Put the lamp in” isn't “schakel de lamp in”.)
    if shows || (last == "in" && first != "schakel") {
        return None;
    }
    let (on, mut what) = switched(said)?;
    what.retain(|w| !LOOSE.contains(w));
    (!what.is_empty()).then_some((on, what))
}

/// A command that what was said may mean.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Meant {
    /// Its names; the first the app has is meant.
    pub labels: &'static [&'static str],
    /// Only while something is selected.
    pub selected: bool,
    /// Only while it is off (true) or on (false): it is to be put on or off.
    pub to: Option<bool>,
    /// Only in a file manager: it was said of files.
    pub files: bool,
}

/// Words that change nothing about which command is meant.
const LOOSE: &[&str] =
    &["these", "those", "them", "ze", "die", "hier", "here", "er", "ook", "too", "weer", "again", "me", "mij", "erbij", "little", "bit", "beetje", "iets", "snel", "quickly", "kunnen", "willen"];
/// What people start a wish with (“I need a new folder”).
const WISHES: &[&[&str]] = &[
    &["i", "want", "to"],
    &["i", "want"],
    &["i", "need", "to"],
    &["i", "need"],
    &["id", "like", "to"],
    &["id", "like"],
    &["i", "would", "like", "to"],
    &["i", "would", "like"],
    &["lets"],
    &["ik", "wil"],
    &["ik", "zou"],
    &["ik", "moet"],
];
/// Too much to do on a wish alone, which may have been said to someone in
/// the room: “I want to close the window”.
const NOT_WISHED: &[&str] = &["close", "close tab", "quit", "move to trash", "delete"];

/// The commands `said` may mean, the likelier first: words as the fast path
/// has them, small and without articles or “please”. As said comes before
/// said in fewer or plainer words.
pub fn meant(said: &[String]) -> Vec<Meant> {
    let said: Vec<&str> = said.iter().map(String::as_str).collect();
    let mut all = named(&said);
    let wish = wish(&said);
    let said = &said[wish..];
    let loose: Vec<&str> = said.iter().filter(|w| !LOOSE.contains(w)).copied().collect();
    for words in [said.to_vec(), plain(said), loose.clone(), plain(&loose)] {
        if !words.is_empty() {
            all.extend(named(&words).into_iter().filter(|m| wish == 0 || !not_wished(m.labels[0])));
        }
    }
    all
}

/// How many words only start a wish.
fn wish(said: &[&str]) -> usize {
    WISHES.iter().find(|w| said.starts_with(w)).map_or(0, |w| w.len())
}

/// What is wished for (“print it” of “I want to print it”), and nothing
/// when no wish was said.
pub fn wished(said: &[String]) -> Option<&[String]> {
    let words: Vec<&str> = said.iter().map(String::as_str).collect();
    Some(&said[wish(&words)..]).filter(|rest| rest.len() < said.len() && !rest.is_empty())
}

/// Whether a wish is too little to do the command named `label`.
pub fn not_wished(label: &str) -> bool {
    NOT_WISHED.contains(&label)
}

/// `said` in the form the sayings have: “laat de liniaal zien” and “de
/// liniaal tonen” as “show liniaal”, “turn it into a list”, “maak er een
/// lijst van” and “zet dit om in een lijst” as “make list”.
fn plain<'a>(said: &[&'a str]) -> Vec<&'a str> {
    let with = |verb: &'a str, rest: &[&'a str]| std::iter::once(verb).chain(rest.iter().copied()).collect::<Vec<_>>();
    match said {
        ["laat", x @ .., "zien"] | [x @ .., "laten", "zien"] | [x @ .., "tonen" | "weergeven" | "bekijken"] | ["bring", x @ .., "back" | "up"] | ["bring", "up" | "back", x @ ..] => with("show", x),
        ["maak", "van", x @ ..] | ["maak", x @ .., "van"] | [x @ .., "van", "maken"] => with("make", x),
        ["give" | "geef", "me" | "mij", x @ ..] => with("make", x),
        ["take" | "bring" | "breng", "me" | "mij", x @ ..] => with("go", x),
        ["turn" | "convert" | "change" | "transform" | "make" | "zet" | "verander" | "maak", x @ ..] => match x.iter().position(|w| matches!(*w, "into" | "om")) {
            Some(i) => {
                let skip = if x[i] == "om" && matches!(x.get(i + 1), Some(&"naar" | &"in" | &"tot")) { 2 } else { 1 };
                with("make", &[&x[..i], &x[i + skip..]].concat())
            }
            None => match x.iter().position(|w| *w == "to") {
                Some(i) if said[0] == "change" => with("make", &[&x[..i], &x[i + 1..]].concat()),
                _ => said.to_vec(),
            },
        },
        _ => said.to_vec(),
    }
}

/// The commands that `said` names from its first word to its last.
fn named(said: &[&str]) -> Vec<Meant> {
    let mut all: Vec<Meant> = Vec::new();
    if let Some((on, what)) = switched(said) {
        all.extend(SWITCHES.iter().filter(|(_, p)| p.iter().any(|p| fits(p, &what))).map(|(labels, _)| Meant { labels, selected: false, to: Some(on), files: false }));
    }
    all.extend(SWITCHES.iter().filter(|(_, p)| p.iter().any(|p| fits(p, said))).map(|(labels, _)| Meant { labels, selected: false, to: None, files: false }));
    let files = said.iter().any(|w| FILES.contains(w));
    all.extend(SAYINGS.iter().filter(|s| s.said.iter().any(|p| fits(p, said))).map(|s| Meant {
        labels: s.labels,
        selected: s.selected,
        // What is bold already would lose it.
        to: s.selected.then_some(true),
        files: files && EDITS.contains(&s.labels[0]),
    }));
    all
}

/// Whether `said` asks for the end (true) or the start (false) of the text,
/// the page or the list in front.
pub fn end(said: &[String]) -> Option<bool> {
    let said: Vec<&str> = said.iter().map(String::as_str).collect();
    let any = |all: &[&str]| all.iter().any(|p| fits(p, &said));
    if any(TO_END) { Some(true) } else { any(TO_BEGIN).then_some(false) }
}

/// Whether to put something on or off, and what.
fn switched<'a>(said: &[&'a str]) -> Option<(bool, Vec<&'a str>)> {
    let (first, last) = (*said.first()?, *said.last()?);
    if said.len() < 2 {
        return None;
    }
    if ON_FIRST.contains(&first) || OFF_FIRST.contains(&first) {
        return Some((ON_FIRST.contains(&first), said[1..].to_vec()));
    }
    if TURNS.contains(&first) {
        // “Turn off the ruler”, “turn the ruler off”.
        for i in [1, said.len() - 1] {
            if ON.contains(&said[i]) || OFF.contains(&said[i]) {
                let what = said.iter().enumerate().filter(|(j, _)| *j != 0 && *j != i).map(|(_, w)| *w).collect();
                return Some((ON.contains(&said[i]), what));
            }
        }
        return None;
    }
    (ON_LAST.contains(&last) || OFF_LAST.contains(&last)).then(|| (ON_LAST.contains(&last), said[..said.len() - 1].to_vec()))
}

/// The verb of a command the speech model wrote with a t too many (“slaat
/// bestand op”): it hears no difference where the next word starts with a d.
pub fn imperative(verb: &str) -> &str {
    match verb {
        "slaat" => "sla",
        "maakt" => "maak",
        "opent" => "open",
        "gaat" => "ga",
        "klikt" => "klik",
        "kiest" => "kies",
        "drukt" => "druk",
        "knipt" => "knip",
        "plakt" => "plak",
        "kopieert" => "kopieer",
        "selecteert" => "selecteer",
        "verwijdert" => "verwijder",
        "vervangt" => "vervang",
        "toont" => "toon",
        "verbergt" => "verberg",
        "sorteert" => "sorteer",
        "bewaart" => "bewaar",
        "exporteert" => "exporteer",
        "vernieuwt" => "vernieuw",
        "hernoemt" => "hernoem",
        v => v,
    }
}

/// Whether `said` fits `saying` from start to end.
fn fits(saying: &str, said: &[&str]) -> bool {
    fn go(saying: &[&str], said: &[&str]) -> bool {
        let Some((token, rest)) = saying.split_first() else { return said.is_empty() };
        let (words, optional) = token.strip_suffix('?').map_or((*token, false), |t| (t, true));
        said.split_first().is_some_and(|(w, after)| one_of(words, w) && go(rest, after)) || (optional && go(rest, said))
    }
    // Most sayings can't fit: a word that must be there isn't.
    let tokens: Vec<&str> = saying.split(' ').collect();
    tokens.iter().filter(|t| !t.ends_with('?')).count() <= said.len() && go(&tokens, said)
}

fn one_of(words: &str, w: &str) -> bool {
    words.split('|').any(|x| match x.strip_prefix('$') {
        Some(set) => SETS.iter().any(|(name, words)| *name == set && words.contains(&w)),
        None => x == w,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every set a saying names is there, and no saying is a lone optional
    /// word, which would fit nothing said at all.
    #[test]
    fn the_sayings_are_well_formed() {
        for p in SAYINGS.iter().flat_map(|s| s.said).chain(SWITCHES.iter().flat_map(|(_, p)| *p)).chain(TO_END).chain(TO_BEGIN) {
            assert!(!fits(p, &[]), "{p:?} fits nothing said");
            for w in p.split(' ').flat_map(|t| t.trim_end_matches('?').split('|')) {
                assert!(!w.is_empty() && w.strip_prefix('$').is_none_or(|set| SETS.iter().any(|(n, _)| *n == set)), "{w:?} in {p:?}");
            }
        }
    }

    fn first(said: &str) -> Option<&'static str> {
        meant(&said.split(' ').map(str::to_owned).collect::<Vec<_>>()).first().map(|m| m.labels[0])
    }

    /// The same command in the forms people give it.
    #[test]
    fn other_forms_say_the_same() {
        for (said, label) in [
            ("sla bestand op", "save"),
            ("bestand opslaan", "save"),
            ("i need new folder", "new folder"),
            ("maak hier nieuwe map aan", "new folder"),
            ("turn into numbered list", "numbered list"),
            ("zet om in genummerde lijst", "numbered list"),
            ("maak hier genummerde lijst van", "numbered list"),
            ("liniaal laten zien", "show ruler"),
            ("laat liniaal zien", "show ruler"),
            ("sort these by date", "sort by modified"),
        ] {
            assert_eq!(first(said), Some(label), "{said:?}");
        }
        assert_eq!(first("sort by file"), None);
        // Said to someone in the room as well as not.
        assert_eq!(first("i want to close window"), None);
        assert_eq!(first("doe raam dicht"), None);
    }

    #[test]
    fn on_and_off() {
        let to = |said: &str| meant(&said.split(' ').map(str::to_owned).collect::<Vec<_>>()).first().map(|m| (m.labels[0], m.to));
        for said in ["zet regelnummers aan", "turn on line numbers", "toon regelnummers", "regelnummers inschakelen"] {
            assert_eq!(to(said), Some(("line numbers", Some(true))), "{said:?}");
        }
        for said in ["zet regelnummers uit", "turn line numbers off", "hide line numbers", "regelnummers uitzetten"] {
            assert_eq!(to(said), Some(("line numbers", Some(false))), "{said:?}");
        }
        assert_eq!(to("regelnummers"), Some(("line numbers", None)));
    }

    #[test]
    fn what_is_put_on_or_off() {
        let what = |said: &str| put_on_or_off(&said.split(' ').map(str::to_owned).collect::<Vec<_>>()).map(|(on, w)| (w.join(" "), on));
        for said in ["turn off light", "turn light off", "switch off light", "light off", "doe licht uit", "zet licht weer uit", "licht uitdoen", "disable light", "i want to turn off light"] {
            assert!(what(said).is_some_and(|(w, on)| ["light", "licht"].contains(&w.as_str()) && !on), "{said:?}");
        }
        for said in ["turn on desk lamp", "schakel desk lamp in", "desk lamp aan", "zet desk lamp aan"] {
            assert_eq!(what(said), Some(("desk lamp".to_owned(), true)), "{said:?}");
        }
        for said in ["turn light", "turn off", "turn off light in hall and open mail", "light", "put light in", "laat licht aan", "show light", "uit"] {
            assert!(what(said).is_none_or(|(w, _)| !["light", "licht"].contains(&w.as_str())), "{said:?}");
        }
    }
}
