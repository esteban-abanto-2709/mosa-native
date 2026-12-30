use std::hash::{BuildHasher, RandomState};

use super::{DRAWINGS, fold, forms};

const SHORTEST_NAME: usize = 3;
const SHORTEST_PART: usize = 4;

const PASTELS: [u32; 7] = [
    0xd9ed92, 0x99d98c, 0x52b69a, 0x4aaba2, 0x5e9cb9, 0x95acbd, 0xb8c7d1,
];

const GENERIC: [&str; 12] = [
    "star",
    "heart",
    "lightbulb",
    "sparkle",
    "flag",
    "rocket",
    "compass",
    "leaf",
    "planet",
    "puzzle-piece",
    "shooting-star",
    "cube",
];

const WORDS: [(&str, &str); 70] = [
    (
        "airplane",
        "viaje viajar vuelo travel trip vacation vacacion vacaciones",
    ),
    ("baby", "bebe"),
    (
        "barbell",
        "ejercicio gimnasio entrenamiento gym workout training fitness",
    ),
    ("bed", "dormitorio habitacion bedroom"),
    (
        "book-open",
        "historia cuento capitulo story stories chapter lore",
    ),
    (
        "books",
        "libro novela lectura biblioteca book novel reading library",
    ),
    ("brain", "mente psicologia mind psychology"),
    (
        "briefcase",
        "trabajo oficina empleo negocio work job office business",
    ),
    ("buildings", "ciudad city cities"),
    ("bug", "error errores"),
    ("cake", "cumpleanos pastel birthday"),
    (
        "calendar",
        "calendario agenda fecha evento horario event schedule",
    ),
    ("camera", "foto fotografia photo photography"),
    ("car", "coche carro auto"),
    ("castle-turret", "castillo reino castle kingdom"),
    ("cat", "gato"),
    (
        "chart-bar",
        "estadistica datos ventas statistics data sales",
    ),
    (
        "chats",
        "dialogo conversacion charla dialogue dialog conversation",
    ),
    ("check-square", "tarea pendiente task todo"),
    ("clock", "tiempo hora time"),
    ("code", "codigo programacion software programming web"),
    ("coffee", "cafe"),
    ("confetti", "fiesta celebracion party parties celebration"),
    ("cooking-pot", "receta cocina recipe cooking kitchen"),
    (
        "currency-dollar",
        "dinero finanzas presupuesto money finance budget",
    ),
    ("dog", "perro"),
    ("dress", "ropa moda vestuario clothes fashion outfit"),
    ("envelope", "correo carta mail email letter"),
    ("film-slate", "pelicula cine video movie film cinema"),
    ("film-script", "guion script screenplay"),
    ("fire", "fuego"),
    ("first-aid", "salud medicina health medicine"),
    ("fish", "pez peces pescado"),
    ("flower", "flor jardin garden"),
    ("folder", "archivo documento file document"),
    (
        "fork-knife",
        "comida menu cena almuerzo desayuno restaurante food meal dinner lunch breakfast restaurant",
    ),
    (
        "game-controller",
        "juego videojuego nivel niveles game videogame level",
    ),
    ("gear", "configuracion ajuste settings"),
    ("ghost", "monstruo enemigo fantasma monster enemy enemies"),
    ("gift", "regalo navidad christmas present"),
    ("globe", "mundo world"),
    (
        "graduation-cap",
        "escuela colegio universidad estudio clase curso school university study studies class course",
    ),
    ("hammer", "herramienta construccion tool construction"),
    ("handshake", "cliente client customer"),
    ("heart", "amor love"),
    ("house", "casa hogar home"),
    ("image", "imagen imagenes picture"),
    ("kanban", "proyecto project"),
    ("lightbulb", "idea"),
    ("magic-wand", "magia hechizo magic spell"),
    (
        "magnifying-glass",
        "investigacion referencia research reference",
    ),
    ("map-trifold", "mapa"),
    ("map-pin", "lugar ubicacion place location"),
    ("megaphone", "publicidad marketing advertising"),
    ("moon", "luna noche night"),
    ("mountains", "montana paisaje mountain landscape"),
    ("music-notes", "musica cancion canciones music song"),
    ("note", "nota"),
    ("paint-brush", "pintura dibujo painting drawing"),
    ("palette", "arte diseno color colores art design"),
    ("paw-print", "animal animales mascota pet"),
    ("plant", "planta naturaleza nature"),
    ("rocket", "nave espacio space spaceship"),
    ("scroll", "mision misiones quest mission"),
    ("shopping-cart", "compra shopping groceries"),
    ("soccer-ball", "deporte futbol sport soccer"),
    ("sun", "sol verano summer"),
    ("sword", "arma guerra batalla weapon war battle"),
    ("target", "meta objetivo goal objective"),
    (
        "users",
        "personaje persona gente equipo familia amigo invitado character people team family families friend guest",
    ),
];

pub fn choose(name: &str) -> &'static str {
    let text = fold(name);
    let words = text.split(|c: char| !c.is_ascii_alphanumeric());
    let forms: Vec<_> = words.flat_map(forms).collect();
    let find = |find: fn(&str) -> Option<&'static str>| forms.iter().find_map(|form| find(form));
    find(listed)
        .or_else(|| find(drawn))
        .unwrap_or_else(|| any(&GENERIC))
}

pub fn pastel() -> u32 {
    any(&PASTELS)
}

fn listed(word: &str) -> Option<&'static str> {
    let has = |words: &str| words.split(' ').any(|it| it == word);
    let (icon, _) = WORDS.iter().find(|(_, words)| has(words))?;
    Some(icon)
}

fn drawn(word: &str) -> Option<&'static str> {
    let is_whole = |name: &str| name == word && name.len() >= SHORTEST_NAME;
    let is_part = |name: &str| {
        word.len() >= SHORTEST_PART
            && !name.contains("-logo")
            && name.split('-').any(|it| it == word)
    };
    let names = DRAWINGS.iter().map(|icon| icon.name);
    let found = names.filter(|name| is_whole(name) || is_part(name));
    found.min_by_key(|name| name.len())
}

fn any<T: Copy>(options: &[T]) -> T {
    let random = RandomState::new().hash_one(0) as usize;
    options[random % options.len()]
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::super::find;
    use super::{GENERIC, PASTELS, WORDS, choose, pastel};

    #[test]
    fn every_icon_exists_and_no_word_has_two() {
        let icons = WORDS.iter().map(|(icon, _)| icon).chain(&GENERIC);
        for icon in icons {
            assert!(find(icon).is_some(), "{icon}");
        }
        let mut seen = HashSet::new();
        for word in WORDS.iter().flat_map(|(_, words)| words.split(' ')) {
            assert!(word.bytes().all(|it| it.is_ascii_lowercase()), "{word}");
            assert!(seen.insert(word), "{word}");
        }
    }

    #[test]
    fn a_name_finds_its_icon_in_both_languages() {
        for (name, icon) in [
            ("Personajes", "users"),
            ("CHARACTERS", "users"),
            ("M\u{fa}sica", "music-notes"),
            ("Mu\u{301}sica y luces", "music-notes"),
            ("Dise\u{f1}o de niveles", "palette"),
            ("The house", "house"),
            ("Canciones", "music-notes"),
            ("Metas 2027", "target"),
            ("Guitars", "guitar"),
            ("Car", "car"),
        ] {
            assert_eq!(choose(name), icon, "{name}");
        }
    }

    #[test]
    fn a_name_without_an_icon_gets_a_generic_one() {
        for name in [
            "Xyz",
            "Untitled",
            "\u{65e5}\u{672c}",
            "TikTok",
            "to the",
            "a.b",
        ] {
            assert!(GENERIC.contains(&choose(name)), "{name}");
        }
        assert!(PASTELS.contains(&pastel()));
    }
}
