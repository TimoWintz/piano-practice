\version "2.24.0"

%% Sweeping 6/8 solo piano arrangement in C major with arpeggiated left-hand accompaniment and a grand chordal climax.
%% An arrangement for piano-practice, level 4. The melody is in the
%% public domain; this arrangement is dedicated to the public domain under
%% CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "O Holy Night (Cantique de Noël)"
  composer = "Adolphe Adam"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key c \major
  \time 6/8
  % O holy night, the stars are brightly shining
  e'4.-2 e'4 e'8 | g'4.-3~ g'4 g'8 | a'4-4 a'8 f'4-2 a'8-4 | <e' c''>2.-5 |
  g'4-3 g'8 e'4-2 d'8-1 | c'4-1 e'8-2 f'4.-3 | g'4.-4 f'4-3 d'8-2 | c'2.-1 |
  % Long lay the world in sin and error pining
  e'4.-2 e'4 e'8 | g'4.-3~ g'4 g'8 | a'4-4 a'8 f'4-2 a'8-4 | <e' c''>2.-5 |
  g'4-3 g'8 fis'4-2 e'8-1 | <e' b'>4-5 g'8-2 a'4-3 b'8-4 | <dis' b'>4.-4 c''4-5 b'8-4 | <b e'>2.-1 |
  % A thrill of hope, the weary world rejoices
  <d' g'>4.-3 <f' a'>4.-4 | <b d'>4.-1 <d' g'>4.-3 | <e' a'>4-4 <e' g'>8-3 <e' c''>4-5 e'8-1 | <f' a'>4.-4 <e' g'>4.-3 |
  % Fall on your knees! O hear the angel voices!
  <e' a' c''>4.-5~ <e' a' c''>4 <e' b'>8-4 | <e' g' b'>4.-4~ <e' g' b'>4 <e' g' b'>8 | <f' a' d''>4.-5 <f' a'>4-2 <f' a'>8 | <e' a' c''>4.-5~ <e' a' c''>4 <e' a' c''>8 |
  % O night divine! O night when Christ was born!
  <g' c'' e''>4.-5~ <g' c'' e''>4 <f' b' d''>8-4 | <e' g' c''>4.-4~ <e' g' c''>4 <f' a' b'>8-3 | <e' g'>4.-2~ <e' g'>8 <f' a'>-3 <e' g'>-2 | <e' g'>4.-2~ <e' g'>4 <e' c''>8-4 |
  <f' b' d''>4.-5~ <f' b' d''>4 <f' g'>8-1 | <g' c'' e''>4.-5~ <g' c'' e''>4 <f' a' d''>8-4 | <e' g' c''>4.-4 <f' g' b'>4-3 <f' g' c''>8-4 | <e' g' c''>2.-5 |
  \bar "|."
}

lower = {
  \clef bass
  \key c \major
  \time 6/8
  c,8-5 g, c e c g, | c,8 g, c e c g, | f,8-5 c f a f c | c,8-5 g, c e c g, |
  c,8-5 g, c e c g, | c,8 g, c f, c f | g,8-5 d g b g d | c,8-5 g, c e g c |
  c,8-5 g, c e c g, | c,8 g, c e c g, | f,8-5 c f a f c | c,8-5 g, c e c g, |
  e,8-5 b, e g e b, | e,8 b, e g e b, | b,,8-5 fis, b, dis b, fis, | e,8-5 b, e g e b, |
  g,8-5 d g b g d | g,8 d g b g d | c,8-5 g, c e c g, | g,8-5 d g c, g, c |
  a,8-5 e a c' a e | e,8-5 b, e g e b, | d,8-5 a, d f d a, | a,8-5 e a c' a e |
  c,8-5 g, c g, d g | c,8-5 g, c f, c f | c,8-5 g, c e c g, | c,8-5 g, c e c g, |
  g,8-5 d g b g d | c,8-5 g, c f, c f | g,8-5 d g g, d g | <c, g, c>2. |
  \bar "|."
}

\score {
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \layout { }
  \midi { \tempo 4 = 68 }
}
