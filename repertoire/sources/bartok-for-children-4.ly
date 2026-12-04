\version "2.24.0"

%% Béla Bartók, For Children (Gyermekeknek), Book 1 no. IV, on the
%% folk song "Elvesztettem zsebkendőmet".
%% Transcribed for piano-practice from the first edition: Rozsnyai Károly,
%% Budapest, 1909 (plates R.K. 376-378), which is in the public domain. The
%% later revised edition (1945) is not used. This transcription is dedicated
%% to the public domain under CC0 1.0

\header {
  title = "Elvesztettem zsebkendőmet"
  subtitle = "For Children, book 1 no. 4"
  composer = "Béla Bartók"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key c \major
  \time 2/4
  \tempo "Allegro"
  R2 | R2 | R2 | R2 |
  g'8-5\p( e' f' d' | e' d' e' c') | d'( f' e' d' | g'4--) g'-- |
  g'8( e' f' d' | e' d' e' c') | d'( f' e' d' | c'4--) c'-- |
  R2 | R2 | R2 | R2 |
  d''8-5\mf( b' c'' a' | b' a' b' g') | a'( c'' b' a' | d''4--) d''-- |
  d''8( b' c'' a' | b' a' b' g') | a'( c'' b' a' | g'4--) g'-- |
  R2 | R2 | R2 | R2 | R2 |
  g'8-5\p^\markup { \italic "a tempo" }( e' f' d' | e' d' e' c') | d'( f' e' d' | g'4--) g'-- |
  g'8( e' f' d' | e' d' e' c') | d'( f' e' d' | c'4--)_\markup { \italic dim. } c'-- |
  R2 | d'8( f' e' d' | g'4--) g'-- |
  R2 | d'8\pp( f' e' d' | c'4--) c'-- |
  R2 | R2 | R2 | R2 | R2 | R2 | R2 |
  <e''-2 g''-4>2\p\fermata |
  \bar "|."
}

lower = {
  \clef bass
  \key c \major
  \time 2/4
  g8-1\p( c-5 a-1 g-2 | a g a g | a g a g | a g a g | a g a g) |
  R2 |
  g8-1( c-5 f c | e c d c | e c f c | g c g c |
  g c f c | e c d c | e c_\markup { \italic cresc. } f c | g c) a-1( g-2 |
  a g a g | a g a g | a g a g) | R2 |
  d'8-1\mf( g-5 c' g | b g a g | b g c' g | d' g d' g) |
  d'( g c' g | b g a g | a g a g-5) \bar "||"
  a-1(_\markup { \italic "cresc. molto" } g f g | a g f g | a g f g\f | a\> g f-3 c-5 | c4)\! r |
  R2 |
  g8-1( c-5 f c | e c d c | e c f c | g c g c) |
  g( c f c | e c d c | e c f c | g c) r4 | e8( c d c |
  e c f c | g c) r4 |
  d8\p( f e d | d\< f e d | g\> f d c)\! |
  d( f e d | g f d c) |
  d(_\markup { \italic "cresc. e ritard." } f g f | d c g f) |
  c2\f | c2\fermata |
  \bar "|."
}

\score {
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \layout { }
  \midi { \tempo 4 = 90 }
}
