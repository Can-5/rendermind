//! Makes training sentences in English and Turkish, together with the right answer.

use rmsf::SoundKind::{self, *};
use sound::net::{Example, Output, tokens};

pub struct Dice(u64);

impl Dice {
    pub fn new(seed: u64) -> Self {
        // Mixed well, or neighbouring seeds would give the same numbers a few places apart.
        let mut z = seed ^ 0xA076_1D64_78BD_642F;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        Self(z ^ (z >> 31))
    }
    pub fn unit(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    }
    fn chance(&mut self, p: f32) -> bool {
        self.unit() < p
    }
    fn pick<'a, T>(&mut self, list: &'a [T]) -> &'a T {
        &list[(self.unit() * list.len() as f32) as usize % list.len()]
    }
}

struct Lang {
    /// Ways to name each kind, separated by "|".
    names: &'static [(SoundKind, &'static str)],
    /// Places and events that bring sounds with them: kind, level, pace, distance.
    scenes: &'static [(&'static str, &'static [Given])],
    /// Words before or after a name: text, which value, how much.
    before: &'static [(&'static str, usize, f32)],
    after: &'static [(&'static str, usize, f32)],
    join: &'static [&'static str],
    /// "{}" is where the unwanted sound goes.
    without: &'static [&'static str],
    quiet: &'static [&'static str],
    start: &'static [&'static str],
    /// Sounds the synthesiser cannot make, and things that only look like the ones it can.
    unknown: &'static str,
    /// Everyday words that say nothing about sound.
    filler: &'static str,
}

type Given = (SoundKind, f32, f32, f32);

const EN: Lang = Lang {
    names: &[
        (
            Rain,
            "rain|rain tapping the window|a rainstorm|rain drumming on the car|a wet rainy day|rainfall|raindrops|drizzle|downpour|rain falling|rain on the window|rain on the roof|a rain shower|raining|it is raining|rainy weather|pouring rain|rain dripping from leaves|rain hitting the ground|rainy",
        ),
        (Thunder, "thunder|thunderclap|a thunder strike|rolling thunder|thunder rumbling|lightning|lightning and thunder|thunder roaring|a clap of thunder"),
        (Wind, "wind|breeze|wind blowing|gusts of wind|a gale|howling wind|windy weather|wind in the trees|wind whistling|a cold wind|mountain breeze|windy"),
        (Sea, "sea|ocean|waves|ocean waves|sea waves|surf|waves breaking on the shore|waves on the beach|waves crashing|the tide|waves hitting the rocks|seaside"),
        (
            Stream,
            "stream|a small waterfall|water trickling|rapids|a river in the valley|river|a creek|running water|water flowing|a brook|a waterfall|flowing river|babbling brook|a small stream|water running over stones|a fountain|bubbling water",
        ),
        (
            Fire,
            "fire|a wood stove|a burning torch|embers crackling|sitting by the fire|campfire|fireplace|crackling fire|burning wood|flames|a bonfire|logs burning|fire burning|wood crackling|burning logs",
        ),
        (
            Birds,
            "birds|an owl|a crow cawing|gulls crying|pigeons cooing|a woodland bird|birdsong|birds singing|birds chirping|a bird chirping|chirping|tweeting birds|a songbird|sparrows|seagulls|a nightingale singing|morning birds|a robin",
        ),
        (Crickets, "crickets|cicadas|crickets chirping|night insects|insects|cicadas buzzing|grasshoppers"),
        (
            Footsteps,
            "footsteps|a soldier marches|marching boots|someone strolls along|footsteps in the snow|she walks through leaves|a hiker walking|horses walking|he is running away|walks up the stairs|steps|walking|someone walking|a person walking|running feet|footfalls|walking on gravel|boots on the floor|high heels|he walks|she is walking|a man running|he runs|she runs across the hall|walking in snow",
        ),
        (
            Engine,
            "engine|motor|car engine|a sports car|an engine running|motorcycle|a truck engine|engine revving|a race car|driving a car|tractor|a car driving|engine idling|a motorbike|the car accelerates|machine motor",
        ),
        (Traffic, "traffic|cars passing|passing cars|a highway|road noise|city traffic|cars on the road|a busy road|rush hour|vehicles passing by|cars going by|a motorway"),
        (
            Crowd,
            "crowd|a woman laughing|people laughing|laughter|a man speaking|friends chatting|children playing|applause|kids shouting|guests talking|people talking|voices|chatter|a crowd talking|murmuring people|conversation|an audience|people chatting|crowd noise|a group of people|cheering fans|spectators|people shouting",
        ),
        (Clock, "clock|clock ticking|a ticking clock|tick tock|a wall clock|a watch ticking|pocket watch|the clock ticks|ticking|grandfather clock"),
        (
            Bell,
            "bell|the tower strikes noon|a school bell|a bicycle bell|a doorbell|church bells|bell ringing|a ringing bell|bells|bell tolling|temple bell|chimes|the bell rings|bells tolling",
        ),
        (Knock, "knock|knocking|knock on the door|someone knocking at the door|door knock|knocking on wood|banging on the door|he knocks on the door|a knock at the door"),
        (Whoosh, "whoosh|swoosh|a swish|transition sound|a transition effect|something flying past|a sword swing|a fast pass by|whooshing|swish of a sword|title whoosh"),
        (Hum, "hum|room tone|humming|electrical hum|an air conditioner|a fan humming|a low hum|a fridge humming|machine room hum|ventilation|a computer humming|a drone"),
        (
            Music,
            "music|a violin solo|jazz|light jazz|a piano|a guitar|drums|a flute|a cello|a concert|a lullaby|an accordion|techno|a choir with organ|background music|a melody|ambient music|piano music|soft music|cinematic music|a soundtrack|synth pads|a song|guitar music|film music|an orchestra",
        ),
    ],
    scenes: &[
        ("a storm", &[(Rain, 0.85, 0.5, 0.3), (Thunder, 0.7, 0.5, 0.3), (Wind, 0.8, 0.6, 0.3)]),
        ("a thunderstorm", &[(Rain, 0.85, 0.5, 0.3), (Thunder, 0.75, 0.5, 0.3)]),
        ("stormy night", &[(Rain, 0.85, 0.5, 0.3), (Thunder, 0.7, 0.5, 0.3), (Wind, 0.8, 0.6, 0.3)]),
        ("a forest", &[(Birds, 0.5, 0.5, 0.3)]),
        ("in the woods", &[(Birds, 0.5, 0.5, 0.3)]),
        ("in a garden", &[(Birds, 0.5, 0.5, 0.3)]),
        ("spring morning", &[(Birds, 0.5, 0.5, 0.3)]),
        ("on the beach", &[(Sea, 0.5, 0.5, 0.3)]),
        ("at the seaside", &[(Sea, 0.5, 0.5, 0.3)]),
        ("a city", &[(Traffic, 0.5, 0.5, 0.3)]),
        ("a futuristic city", &[(Traffic, 0.5, 0.5, 0.3)]),
        ("a city street", &[(Traffic, 0.5, 0.5, 0.3)]),
        ("downtown", &[(Traffic, 0.5, 0.5, 0.3)]),
        ("in a cafe", &[(Crowd, 0.5, 0.5, 0.3)]),
        ("a busy restaurant", &[(Crowd, 0.6, 0.5, 0.3)]),
        ("a market", &[(Crowd, 0.5, 0.5, 0.3)]),
        ("a crowded market", &[(Crowd, 0.65, 0.5, 0.3)]),
        ("in a stadium", &[(Crowd, 0.85, 0.5, 0.3)]),
        ("at a party", &[(Crowd, 0.6, 0.5, 0.3), (Music, 0.6, 0.6, 0.3)]),
        ("a summer night", &[(Crickets, 0.5, 0.5, 0.3)]),
        ("inside a spaceship", &[(Hum, 0.5, 0.5, 0.3)]),
        ("an empty office", &[(Hum, 0.4, 0.5, 0.3)]),
        ("server room", &[(Hum, 0.6, 0.5, 0.3)]),
        ("a race track", &[(Engine, 0.8, 0.9, 0.3)]),
        ("camping by the fire", &[(Fire, 0.5, 0.5, 0.3)]),
    ],
    before: &[
        ("light", 1, 0.2),
        ("soft", 1, 0.2),
        ("gentle", 1, 0.2),
        ("quiet", 1, 0.2),
        ("faint", 1, 0.12),
        ("calm", 1, 0.25),
        ("weak", 1, 0.2),
        ("subtle", 1, 0.2),
        ("heavy", 1, 0.85),
        ("loud", 1, 0.88),
        ("strong", 1, 0.85),
        ("intense", 1, 0.88),
        ("violent", 1, 0.93),
        ("powerful", 1, 0.88),
        ("very loud", 1, 0.95),
        ("huge", 1, 0.88),
        ("slow", 2, 0.2),
        ("very slow", 2, 0.1),
        ("lazy", 2, 0.2),
        ("fast", 2, 0.85),
        ("quick", 2, 0.85),
        ("rapid", 2, 0.9),
        ("hurried", 2, 0.85),
        ("very fast", 2, 0.95),
        ("distant", 3, 0.8),
        ("far away", 3, 0.85),
        ("faraway", 3, 0.85),
        ("close", 3, 0.08),
        ("nearby", 3, 0.12),
        ("far off", 3, 0.85),
    ],
    after: &[
        ("in the distance", 3, 0.82),
        ("far away", 3, 0.85),
        ("from afar", 3, 0.85),
        ("far off", 3, 0.85),
        ("somewhere far away", 3, 0.85),
        ("next door", 3, 0.5),
        ("right next to us", 3, 0.05),
        ("very close", 3, 0.05),
        ("close by", 3, 0.1),
        ("up close", 3, 0.05),
        ("softly", 1, 0.2),
        ("gently", 1, 0.2),
        ("quietly", 1, 0.18),
        ("loudly", 1, 0.88),
        ("heavily", 1, 0.86),
        ("violently", 1, 0.93),
        ("hard", 1, 0.85),
        ("slowly", 2, 0.2),
        ("quickly", 2, 0.85),
        ("fast", 2, 0.85),
        ("rapidly", 2, 0.9),
        ("at full speed", 2, 0.95),
        ("in a hurry", 2, 0.88),
    ],
    join: &[" and ", ", ", " with ", " and ", " while ", ", then ", " plus ", " over ", " and some ", ", only ", ", just "],
    without: &["without {}", "no {}", "but no {}", "without any {}", "there is no {}"],
    quiet: &[
        "a red apple on a wooden table",
        "a modern sunlit room",
        "a white shelf",
        "three books",
        "the camera moves slowly",
        "a blue vase",
        "a glass of water on a desk",
        "a portrait of an old man",
        "a yellow chair",
        "in the evening",
        "at night",
        "a small village",
        "on a sunny day",
        "a cinematic shot",
        "a tall building",
        "in the mountains",
        "a wooden floor",
        "in a corridor",
        "in a quiet room",
        "a quiet place",
        "on a warm day",
        "a white cup",
        "a silver spoon",
        "close up of a flower",
        "a futuristic scene",
        "ten seconds long",
        "an old house",
        "a dark hall",
        "a child's bedroom",
        "in winter",
        "on a cold morning",
        "in an empty hall",
        "on the front door",
        "through the trees",
    ],
    start: &["", "", "", "", "the sound of ", "sound of ", "I want ", "create ", "make ", "a scene with ", "play ", "we hear ", "you can hear ", "ambience of ", "generate "],
    unknown: "a dog barking|a cat meowing|a gunshot|shots fired|an explosion|glass breaking|glass shattering|a baby crying|a phone ringing|typing on a keyboard|a horse neighing|a cow mooing|a sheep|a wolf howling|a snake hissing|a frog croaking|a helicopter|a zipper|scissors cutting paper|a camera shutter|a door creaking|a door closing|paper tearing|a heartbeat|snoring|a cough|a sneeze|a kiss|coins dropping|dice rolling|a whip|a hammer|a drill|a siren|an alarm|a car horn|a robot voice|a laser|frying eggs|a cork popping|pouring coffee|chewing|a bee|a rooster|an elephant|a kettle boiling|a train of thought|a raincoat|a rainbow|a painting of a landscape|a windscreen|a fireman|a bellboy|a clockwork toy|a seat|a seal|a season|a bird cage|a watchman|a streamer|a motorhome|a crowdfunding page|a birdwatcher's hat|a musical score on paper|a stepmother",
    filler: "table chair window garden mountain field desert school lamp kitchen painting mirror bridge tower castle book letter hat coat shoe bread cheese apple lemon coffee tea plate spoon knife bottle glass cup box bag bed pillow blanket carpet curtain wall roof stone sand grass flower tree leaf snow ice cloud sun moon star sky light shadow colour blue red green yellow white black old young small big tall narrow wide beautiful strange empty full warm cold sweet doctor teacher farmer king queen boy girl woman man friend mother father brother holds looks opens closes takes gives reads writes paints builds cuts thinks waits sleeps dreams stands sits lies falls grows turns lost found under behind between above beside during after before never always again only just",
};

const TR: Lang = Lang {
    names: &[
        (
            Rain,
            "yağmur|camı döven yağmur|sicim gibi yağmur|yağmurda|yağmurun sesi|yağmur sesi|yağan yağmur|yağmur yağıyor|sağanak|sağanak yağış|çisenti|çiseleyen yağmur|yağmur damlaları|çatıya vuran yağmur|cama vuran yağmur damlaları|yağmurlu hava|yağmurlu|damlayan yağmur|bardaktan boşalan yağmur",
        ),
        (Thunder, "gök gürültüsü|şimşek|yıldırım|gök gürlemesi|gök gürlüyor|şimşek çakıyor|yıldırım düşüyor|gürleyen gök|şimşek sesi"),
        (Wind, "rüzgar|rüzgar sesi|esinti|esen rüzgar|rüzgar esiyor|uğuldayan rüzgar|rüzgarlı hava|rüzgarın uğultusu|meltem|poyraz|rüzgarlı|ağaçlarda rüzgar"),
        (
            Sea,
            "deniz|dalga|dalgalar|dalga sesi|deniz sesi|okyanus|denizin dalgaları|kıyıya vuran dalgalar|kayalara çarpan dalgalar|deniz dalgaları|okyanus dalgaları|dalgalı deniz",
        ),
        (
            Stream,
            "dere|küçük şelale|damlayan musluk|çayın akışı|akan çeşme|nehir|ırmak|akan su|su sesi|dere sesi|şelale|akan nehir|çeşme|akarsu|şırıldayan su|taşların arasından akan su|çağlayan|su şırıltısı",
        ),
        (
            Fire,
            "ateş|soba|yanan soba|soba başında|közler çıtırdıyor|mangal|meşale|kamp ateşi|şömine|yanan odun|ateş çıtırtısı|yanan ateş|alevler|odun çıtırtısı|yangın|şömine ateşi|çıtırdayan ateş|odunlar yanıyor",
        ),
        (
            Birds,
            "kuşlar|martı çığlıkları|baykuş|karga|güvercinler|horoz ve kuşlar|kuş sesi|kuş sesleri|kuş cıvıltısı|kuş cıvıltıları|öten kuşlar|kuşlar ötüyor|serçeler|martılar|bülbül|cıvıldayan kuşlar|ötüşen kuşlar",
        ),
        (Crickets, "cırcır böceği|cırcır böcekleri|ağustos böcekleri|böcek sesleri|gece böcekleri|cırcır böceklerinin sesi|çekirgeler"),
        (
            Footsteps,
            "ayak sesleri|yürüyorum|yürüyor|koşuyor|merdivenden çıkan biri|yapraklara basarak yürüyor|asker yürüyüşü|adam koşarak kaçıyor|karda yürüyor|postal sesleri|ayak sesi|adımlar|adım sesleri|yürüyen biri|yürüyen adam|biri yürüyor|koşan biri|topuklu ayakkabı|birinin adımları|koşan adımlar|yürüme sesi|karda yürüyen biri|koşan çocuk|adım sesi",
        ),
        (
            Engine,
            "motor|motor sesi|araba motoru|spor araba|çalışan motor|motosiklet|kamyon motoru|yarış arabası|traktör|araba sürüyor|giden araba|motorun sesi|gaz veren araba|motosiklet sesi",
        ),
        (
            Traffic,
            "trafik|trafik sesi|geçen arabalar|arabalar geçiyor|otoyol|işlek yol|yoğun trafik|cadde gürültüsü|araçlar geçiyor|yoldan geçen araçlar|şehir trafiği|şehir gürültüsü",
        ),
        (
            Crowd,
            "kalabalık|gülen insanlar|bir kadın gülüyor|kahkahalar|sohbet|oynayan çocuklar|alkış|bir adam konuşuyor|misafirler sohbet ediyor|konuşan insanlar|insan sesleri|insanlar konuşuyor|kalabalık sesi|uğuldayan kalabalık|sohbet eden insanlar|seyirciler|bağıran insanlar|kalabalığın sesi|tezahürat|konuşmalar",
        ),
        (Clock, "saat|saat sesi|tik tak|saat tıkırtısı|duvar saati|saatin tıkırtısı|tik tak eden saat|kol saati|saatin tik takları|tıkırdayan saat"),
        (Bell, "çan|okul zili|kapı zili|bisiklet zili|saat kulesi çalıyor|çan sesi|kilise çanı|çanlar|çalan çan|zil sesi|çan çalıyor|çanlar çalıyor|zil|tapınak çanı"),
        (
            Knock,
            "kapı çalma sesi|kapı çalınıyor|kapıya vuruluyor|kapıya vuran biri|kapı tıklaması|kapı vurma|kapıyı çalan biri|tahtaya vurma|kapıya vurdu|kapı çalıyor|kapıyı yumrukluyor",
        ),
        (Whoosh, "vınlama|geçiş sesi|geçiş efekti|kılıç sesi|kılıç savurma|yanımızdan geçen bir şey|vın sesi|savrulan kılıç|vızıldayıp geçen ok|uçup geçme sesi"),
        (Hum, "uğultu|oda sesi|elektrik uğultusu|klima|vantilatör|makine uğultusu|buzdolabı uğultusu|havalandırma|bilgisayar fanı|derin uğultu|odanın uğultusu|klima sesi"),
        (
            Music,
            "müzik|caz|hafif caz|keman|gitar|davul|bağlama|ney|konser|piyano çalıyor|ninni|keman solosu|arka plan müziği|melodi|piyano müziği|hafif müzik|sinematik müzik|fon müziği|şarkı|film müziği|gitar müziği|piyano|orkestra",
        ),
    ],
    scenes: &[
        ("fırtına", &[(Rain, 0.85, 0.5, 0.3), (Thunder, 0.7, 0.5, 0.3), (Wind, 0.8, 0.6, 0.3)]),
        ("fırtınalı bir gece", &[(Rain, 0.85, 0.5, 0.3), (Thunder, 0.7, 0.5, 0.3), (Wind, 0.8, 0.6, 0.3)]),
        ("ormanda", &[(Birds, 0.5, 0.5, 0.3)]),
        ("bir orman", &[(Birds, 0.5, 0.5, 0.3)]),
        ("bahçede", &[(Birds, 0.5, 0.5, 0.3)]),
        ("sahilde", &[(Sea, 0.5, 0.5, 0.3)]),
        ("kumsal", &[(Sea, 0.5, 0.5, 0.3)]),
        ("plajda", &[(Sea, 0.5, 0.5, 0.3)]),
        ("deniz kıyısında", &[(Sea, 0.5, 0.5, 0.3)]),
        ("şehirde", &[(Traffic, 0.5, 0.5, 0.3)]),
        ("bir şehir", &[(Traffic, 0.5, 0.5, 0.3)]),
        ("şehir merkezi", &[(Traffic, 0.5, 0.5, 0.3)]),
        ("işlek bir cadde", &[(Traffic, 0.6, 0.6, 0.3)]),
        ("kafede", &[(Crowd, 0.5, 0.5, 0.3)]),
        ("kalabalık bir restoran", &[(Crowd, 0.6, 0.5, 0.3)]),
        ("pazar yeri", &[(Crowd, 0.6, 0.5, 0.3)]),
        ("stadyumda", &[(Crowd, 0.85, 0.5, 0.3)]),
        ("yaz gecesi", &[(Crickets, 0.5, 0.5, 0.3)]),
        ("uzay gemisinin içi", &[(Hum, 0.5, 0.5, 0.3)]),
        ("boş bir ofis", &[(Hum, 0.4, 0.5, 0.3)]),
        ("yarış pisti", &[(Engine, 0.8, 0.9, 0.3)]),
        ("dere kenarında", &[(Stream, 0.5, 0.5, 0.3)]),
        ("şömine başında", &[(Fire, 0.5, 0.5, 0.3)]),
    ],
    before: &[
        ("hafif", 1, 0.2),
        ("hafif bir", 1, 0.2),
        ("sessiz", 1, 0.18),
        ("yumuşak", 1, 0.2),
        ("kısık", 1, 0.15),
        ("sakin", 1, 0.25),
        ("cılız", 1, 0.15),
        ("az", 1, 0.2),
        ("şiddetli", 1, 0.9),
        ("güçlü", 1, 0.87),
        ("yoğun", 1, 0.85),
        ("sert", 1, 0.86),
        ("gürültülü", 1, 0.88),
        ("kuvvetli", 1, 0.87),
        ("çok şiddetli", 1, 0.95),
        ("yüksek sesli", 1, 0.88),
        ("yavaş", 2, 0.2),
        ("yavaş yavaş", 2, 0.15),
        ("ağır ağır", 2, 0.15),
        ("hızlı", 2, 0.85),
        ("çok hızlı", 2, 0.95),
        ("aceleci", 2, 0.87),
        ("seri", 2, 0.87),
        ("hızla", 2, 0.87),
        ("uzaktan gelen", 3, 0.82),
        ("uzaktaki", 3, 0.82),
        ("uzakta", 3, 0.82),
        ("uzaktan", 3, 0.82),
        ("uzaklardan gelen", 3, 0.88),
        ("yakındaki", 3, 0.1),
        ("yakında", 3, 0.1),
        ("yakından gelen", 3, 0.08),
        ("çok yakın", 3, 0.05),
    ],
    after: &[
        ("uzakta", 3, 0.82),
        ("uzaktan geliyor", 3, 0.82),
        ("çok yakından", 3, 0.05),
        ("yakında", 3, 0.1),
        ("hafifçe", 1, 0.2),
        ("hafiften", 1, 0.2),
        ("şiddetle", 1, 0.9),
        ("yüksek sesle", 1, 0.88),
        ("sessizce", 1, 0.18),
        ("yavaşça", 2, 0.2),
        ("hızla", 2, 0.87),
        ("hızlıca", 2, 0.87),
        ("aceleyle", 2, 0.87),
    ],
    join: &[" ve ", ", ", " ve ", " ile ", " ile birlikte ", ", sonra ", ", bir de ", " eşliğinde ", ", arkada ", ", sadece ", ", yalnızca "],
    without: &["{} yok", "{} olmadan", "{} olmasın", "ama {} yok", "{} istemiyorum", "hiç {} yok"],
    quiet: &[
        "ahşap masada kırmızı elma",
        "güneşli bir oda",
        "beyaz raf",
        "üç kitap",
        "kamera yavaşça yaklaşıyor",
        "mavi bir vazo",
        "masada bir bardak su",
        "yaşlı bir adamın portresi",
        "sarı sandalye",
        "akşam vakti",
        "gece",
        "küçük bir köy",
        "güneşli bir gün",
        "sinematik bir çekim",
        "yüksek bir bina",
        "dağda",
        "ahşap zemin",
        "koridorda",
        "sessiz bir odada",
        "soğuk bir sabah",
        "beyaz bir fincan",
        "gümüş kaşık",
        "on saniyelik video",
        "eski bir ev",
        "karanlık bir salon",
        "çocuk odası",
        "kışın",
        "boş bir salonda",
        "modern bir oda",
        "bir çiçeğin yakın çekimi",
        "sabah",
    ],
    start: &["", "", "", "", "", "bana ", "bir sahne: ", "arka planda ", "sadece "],
    unknown: "köpek havlaması|havlayan köpek|kedi miyavlaması|silah sesi|tüfek atışı|patlama|cam kırılması|kırılan bardak|bebek ağlaması|ağlayan bebek|telefon çalması|klavye sesi|at kişnemesi|inek sesi|koyun meleme sesi|kurt uluması|yılan tıslaması|kurbağa sesi|helikopter|fermuar|makas sesi|fotoğraf makinesi|kapı gıcırtısı|kapının kapanması|kağıt yırtılması|kalp atışı|horlama|öksürük|hapşırık|bozuk para sesi|kırbaç|çekiç|matkap|siren|alarm|korna|robot sesi|lazer|kızartma sesi|mantar patlaması|çiğneme sesi|arı|horoz|fil|düdüklü tencere|yağmurluk|gökkuşağı|manzara resmi|ateşli tartışma|motorin|çanta|çanak|saatlerce|dereotu|derece|kuşak|kuşku|denizci şapkası|rüzgar gülü resmi|müzik öğretmeni|kalabalık olmayan bir oda|adım adım tarif",
    filler: "masa sandalye pencere bahçe dağ tarla çöl okul lamba mutfak tablo ayna köprü kule kale kitap mektup şapka palto ayakkabı ekmek peynir elma limon kahve çay tabak kaşık bıçak şişe bardak fincan kutu çanta yatak yastık battaniye halı perde duvar çatı taş kum çimen çiçek ağaç yaprak kar buz bulut güneş ay yıldız gökyüzü ışık gölge renk mavi kırmızı yeşil sarı beyaz siyah eski genç küçük büyük uzun dar geniş güzel garip boş dolu sıcak soğuk tatlı doktor öğretmen çiftçi kral kraliçe çocuk kız kadın adam arkadaş anne baba kardeş tutuyor bakıyor açıyor kapatıyor alıyor veriyor okuyor yazıyor boyuyor yapıyor kesiyor düşünüyor bekliyor uyuyor duruyor oturuyor düşüyor büyüyor dönüyor kayıp altında arkasında arasında üstünde yanında sonra önce asla hep yine artık limonlu giyen dışarıda içeride",
};

const NONE: Output = Output { presence: 0.0, level: 0.0, pace: 0.0, distance: 0.0 };

pub fn example(dice: &mut Dice) -> Example {
    let turkish = dice.chance(0.5);
    let lang = if turkish { &TR } else { &EN };
    let mut wanted = vec![Some(NONE); SoundKind::ALL.len()];
    let mut parts: Vec<String> = Vec::new();
    let count = [1, 1, 2, 2, 3, 3, 4][(dice.unit() * 7.0) as usize % 7];
    for _ in 0..count {
        let r = dice.unit();
        if r < 0.50 {
            let (kind, names) = dice.pick(lang.names);
            if wanted[*kind as usize].is_none_or(|w| w.presence > 0.5) {
                continue;
            }
            let names: Vec<&str> = names.split('|').collect();
            let mut text = (*dice.pick(&names)).to_owned();
            let mut value = [1.0, natural(&text), 0.5, 0.3];
            for _ in 0..[0, 1, 1, 2][(dice.unit() * 4.0) as usize % 4] {
                let last = dice.chance(0.4);
                let (word, which, amount) = *dice.pick(if last { lang.after } else { lang.before });
                text = if last { format!("{text} {word}") } else { format!("{word} {text}") };
                value[which] = amount;
            }
            // Short words for speed are also in some names.
            if text.contains("koş") || text.contains(" runs") || text.contains("running feet") || text.contains("man running") {
                value[2] = value[2].max(0.8);
            }
            wanted[*kind as usize] = Some(Output { presence: 1.0, level: value[1], pace: value[2], distance: value[3] });
            parts.push(text);
        } else if r < 0.64 {
            let (text, given) = dice.pick(lang.scenes);
            for (kind, level, pace, distance) in *given {
                let w = &mut wanted[*kind as usize];
                if w.is_none_or(|w| w.presence < 0.5) {
                    *w = Some(Output { presence: 1.0, level: *level, pace: *pace, distance: *distance });
                }
            }
            parts.push((*text).to_owned());
        } else if r < 0.72 {
            let (kind, names) = dice.pick(lang.names);
            // Only plain names make sense after "without".
            let Some(name) = names.split('|').next().filter(|_| wanted[*kind as usize].is_some_and(|w| w.presence < 0.5)) else { continue };
            let text = if turkish && dice.chance(0.4) { turkish_without(name) } else { dice.pick(lang.without).replace("{}", name) };
            // Later parts must not ask for it after all.
            wanted[*kind as usize] = None;
            parts.push(text);
            wanted.push(Some(Output { presence: *kind as usize as f32, ..NONE }));
        } else {
            parts.push(nothing(lang, dice));
        }
    }
    // Refused sounds were set aside at the end of the list, so that nothing could switch them on.
    for refused in wanted.split_off(SoundKind::ALL.len()).into_iter().flatten() {
        let w = &mut wanted[refused.presence as usize];
        *w = if w.is_none() { Some(NONE) } else { None };
    }
    if parts.is_empty() {
        parts.push((*dice.pick(lang.quiet)).to_owned());
    }
    let mut text = (*dice.pick(lang.start)).to_owned();
    for (i, p) in parts.iter().enumerate() {
        if i > 0 {
            text.push_str(if dice.chance(0.25) { " " } else { dice.pick(lang.join) });
        } else if !turkish && dice.chance(0.2) {
            text.push_str("a ");
        }
        text.push_str(p);
    }
    Example { tokens: tokens(&typing(&text, dice)), wanted }
}

/// Words that ask for no sound.
fn nothing(lang: &Lang, dice: &mut Dice) -> String {
    let r = dice.unit();
    if r < 0.3 {
        return (*dice.pick(lang.quiet)).to_owned();
    }
    if r < 0.6 {
        let all: Vec<&str> = lang.unknown.split('|').collect();
        return (*dice.pick(&all)).to_owned();
    }
    let all: Vec<&str> = lang.filler.split(' ').collect();
    let mut words: Vec<String> = (0..1 + (dice.unit() * 5.0) as usize).map(|_| (*dice.pick(&all)).to_owned()).collect();
    // Letters at random stand for all the words that the training never shows.
    if dice.chance(0.4) {
        let made = (0..2 + (dice.unit() * 3.0) as usize)
            .map(|_| {
                format!(
                    "{}{}",
                    dice.pick(&["b", "d", "k", "l", "m", "n", "p", "r", "s", "t", "v", "y", "g", "h", "sh", "ch", "f", "z"]),
                    dice.pick(&["a", "e", "i", "o", "u", "an", "er", "il", "ar", "in", "ak", "us"])
                )
            })
            .collect();
        let at = (dice.unit() * words.len() as f32) as usize;
        words.insert(at, made);
    }
    words.join(" ")
}

/// Some names already say how strong the sound is.
fn natural(name: &str) -> f32 {
    let has = |list: &[&str]| list.iter().any(|w| name.contains(w));
    if has(&["drizzle", "breeze", "dripping", "çisen", "çisel", "esinti", "meltem", "soft music", "hafif", "tıklaması"]) {
        0.25
    } else if has(&[
        "downpour",
        "pouring",
        "gale",
        "howling",
        "crashing",
        "roaring",
        "banging",
        "sağanak",
        "bardaktan",
        "uğuldayan rüzgar",
        "şelale",
        "waterfall",
        "yumruk",
        "cheering",
        "shouting",
        "bağıran",
        "tezahürat",
    ]) {
        0.85
    } else {
        0.5
    }
}

/// "rüzgar" becomes "rüzgarsız".
fn turkish_without(name: &str) -> String {
    let vowel = name.chars().rev().find(|c| "aeıioöuü".contains(*c)).unwrap_or('a');
    let ending = match vowel {
        'a' | 'ı' => "sız",
        'e' | 'i' => "siz",
        'o' | 'u' => "suz",
        _ => "süz",
    };
    format!("{name}{ending}")
}

/// Now and then a slip of the keyboard.
fn typing(text: &str, dice: &mut Dice) -> String {
    if !dice.chance(0.15) {
        return text.to_owned();
    }
    let mut c: Vec<char> = text.chars().collect();
    let i = (dice.unit() * c.len() as f32) as usize;
    match dice.unit() {
        r if r < 0.4 && i + 1 < c.len() => c.swap(i, i + 1),
        r if r < 0.8 && c.len() > 3 => {
            c.remove(i.min(c.len() - 1));
        }
        _ => c.insert(i, 'e'),
    }
    c.into_iter().collect()
}
