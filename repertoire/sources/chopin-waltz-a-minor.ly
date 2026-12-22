\version "2.24.0"

%% Waltz in A minor, B. 150 (KK IVb/11) — Frédéric Chopin (ca. 1843–1848).
%% Transcribed from Chopin's public-domain urtext for piano-practice and
%% dedicated to the public domain under CC0 1.0
%% (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "Waltz in A minor, B. 150"
  composer = "Frédéric Chopin"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key a \minor
  \time 3/4
  \partial 4
  e'4-1 |
  % A1 (bars 1-8)
  a'8-2 b' c''4-4 c'' | d''8-2 e'' f''2-4 | b'8-1 c'' d''-1 a''-5 g'' f'' | \acciaccatura { e''16 f'' } e''8-3 dis''-2 e''2-3 |
  a'8-2 b' c''4-4 c'' | d''8-2 e'' f''2-4 | b'8-1 c'' d''-1 a''-5 g'' b'-1 | c''4-2 r e'-1 |
  % A2 (bars 9-16)
  a'8-2 b' c''4-4 c'' | d''8-2 e'' f''2-4 | b'8-1 c'' d''-1 a''-5 g'' f'' | \acciaccatura { e''16 f'' } e''8-3 dis''-2 e''2-3 |
  c''8-1 d'' e''4-3 e'' | f''8-2 g'' a''2-4 | g''4-3 fis''8-2 g''-3 d'''-5 f''-2 | e''2.-1 |
  % B (bars 17-24, repeated)
  \repeat volta 2 {
    e''8-1 fis'' gis'' a''-1 b'' c''' | \acciaccatura { b''16 c''' } b''8-3 a'' e''-1 b''-5 a''4-4 |
    \acciaccatura { a''16 b'' } a''8-3 gis'' e''-1 f'' e''4 | \acciaccatura { e''16 f'' } e''8-3 c''-2 a'-1 b'-3 a'4-2 |
    \tuplet 3/2 { e8-1 gis b } \tuplet 5/4 { e'16-1 gis' b' e''-1 gis'' } b''8.-4 c'''16-5 |
    \acciaccatura { b''16 c''' } b''8-3 a'' e''-1 b''-5 a''4-4 |
    \acciaccatura { a''16 b'' } a''8-3 gis'' e''-1 e'''-5 e'''4 | a''2-2 r4 |
  }
  % C (bars 25-40, repeated)
  \repeat volta 2 {
    a'8-2 b' c''4-4 c'' | d''8-2 e'' f''2-4 | b'8-1 c'' d''-1 a''-5 g'' f'' | \acciaccatura { e''16 f'' } e''8-3 dis''-2 e''2-3 |
    c''8-1 d'' e''4-3 e'' | f''8-2 g'' a''2-4 | dis'8-2 e'-1 fis'4-3 fis' | gis'8-2 a' b'2-4 |
    b'8-1 cis'' d''-3 fis''-5 e'' d'' | cis''8\prall-3 b' cis'' gis'-1 a'-2 fis'-1 |
    \acciaccatura { e''16 fis'' } e''8-3 d'' gis'-1 fis''-5 e''4-4 | \acciaccatura { e''16 fis'' } e''8-3 cis'' a'-1 fis''-5 e''4-4 |
    b''8-1 cis''' d'''-3 fis'''-5 e''' d''' | cis'''8\prall-3 b'' cis''' gis''-1 a''-2 fis''-1 |
    \acciaccatura { e''16 fis'' } e''8-3 d'' gis'-1 fis''-5 e'' gis'-1 | a'4-2 r e'-1 |
  }
  % A' + Coda (bars 41-56)
  a'8-2 b' c''4-4 c'' | d''8-2 e'' f''2-4 | b'8-1 c'' d''-1 a''-5 g'' f'' | \acciaccatura { e''16 f'' } e''8-3 dis''-2 e''2-3 |
  a'8-2 b' c''4-4 c'' | d''8-2 e'' f''2-4 | b'8-1 c'' d''-1 a''-5 g'' b'-1 | c''4-2 r e'-1 |
  a'8-2 b' c''4-4 c'' | d''8-2 e'' f''2-4 | r8 e''8\prall-3 dis''-2 e''-3 b''-5 d''-1 | c''2-2 r4 |
  r8 c'''8-5 b'' a'' g'' f'' | e''8-3 d''-2 cis''-1 d''-2 e'' f'' | e''4\trill-3 dis''8-2 e'' f'' gis'-1 | a'2-2 r4 |
  \bar "|."
}

lower = {
  \clef bass
  \key a \minor
  \time 3/4
  \partial 4
  r4 |
  % A1 (bars 1-8)
  a,,4-5 <a c' e'> <a c' e'> | d,4-5 <a d' f'> <a d' f'> | g,4-5 <g b f'> <g b f'> | c4-5 <g c' e'> <g c' e'> |
  a,4-5 <a c' e'> <a c' e'> | d,4-5 <a d' f'> <a d' f'> | g,4-5 <g b f'> <g b f'> | c4-5 <g c' e'> r |
  % A2 (bars 9-16)
  a,,4-5 <a c' e'> <a c' e'> | d,4-5 <a d' f'> <a d' f'> | g,4-5 <g b f'> <g b f'> | c4-5 <g c' e'> <g c' e'> |
  a,4-5 <a c' e'> <a c' e'> | d,4-5 <a d' f'> <a d' f'> | g,4-5 <g b f'> <g b f'> | c4-5 <g c' e'> <g c' e'> |
  % B (bars 17-24, repeated)
  \repeat volta 2 {
    e,4-5 <e b d'> <e gis d'> | a,4-5 <e a c'> <e a c'> | e,4-5 <e b d'> <e gis d'> | a,4-5 <e a c'> <e a c'> |
    e,4-5 <e b d'> <e gis d'> | a,4-5 <e a c'> <e a c'> | e,4-5 <e b d'> <e gis d'> | a,4-5 <e a c'> r |
  }
  % C (bars 25-40, repeated)
  \repeat volta 2 {
    a,,4-5 <a c' e'> <a c' e'> | d,4-5 <a d' f'> <a d' f'> | g,4-5 <g b f'> <g b f'> | c4-5 <g c' e'> <g c' e'> |
    a,4-5 <a c' e'> <a c' e'> | d,4-5 <a d' f'> <a d' f'> | b,,4-5 <b, fis a> <b, fis a> | e,4-5 <e gis b> <e gis b> |
    e,4-5 <e gis d'> <e gis d'> | a,4-5 <e a cis'> <e a cis'> | e,4-5 <e gis d'> <e gis d'> | a,4-5 <e a cis'> <e a cis'> |
    e,4-5 <e gis d'> <e gis d'> | a,4-5 <e a cis'> <e a cis'> | e,4-5 <e gis d'> <e gis d'> | a,4-5 <e a cis'> r |
  }
  % A' + Coda (bars 41-56)
  a,,4-5 <a c' e'> <a c' e'> | d,4-5 <a d' f'> <a d' f'> | g,4-5 <g b f'> <g b f'> | c4-5 <g c' e'> <g c' e'> |
  a,4-5 <a c' e'> <a c' e'> | d,4-5 <a d' f'> <a d' f'> | g,4-5 <g b f'> <g b f'> | c4-5 <g c' e'> r |
  a,,4-5 <a c' e'> <a c' e'> | d,4-5 <a d' f'> <a d' f'> | e,4-5 <e gis d'> <e gis d'> | a,4-5 <e a c'> r |
  d,4-5 <f a d'> <f a d'> | d,4-5 <f a b> <f a b> | e,4-5 <e a c'> <e gis d'> | a,4-5 <e a c'> r |
  \bar "|."
}

\score {
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \layout { }
}

\score {
  \unfoldRepeats
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \midi { \tempo 4 = 126 }
}
