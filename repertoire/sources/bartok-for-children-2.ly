\version "2.24.0"

%% Béla Bartók, For Children (Gyermekeknek), Book 1 no. II, on the
%% folk song "Süss fel nap".
%% Transcribed for piano-practice from the first edition: Rozsnyai Károly,
%% Budapest, 1909 (plates R.K. 376-378), which is in the public domain. The
%% later revised edition (1945) is not used. This transcription is dedicated
%% to the public domain under CC0 1.0
%% (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "Süss fel nap"
  subtitle = "For Children, book 1 no. 2"
  composer = "Béla Bartók"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key c \major
  \time 2/4
  \tempo "Andante"
  g'4-3--\p_\markup { \italic dolce } f'8( a') | g'4-- r |
  g'4-- f'8( a') | g'4-- r |
  g'8\<( a' g' f' | e'-2\> d' e' f')\! | e'4( d') | c'2 |
  g'4 f'8( a') | g'4 r | g'4 f'8( a') | g'4 r |
  g'8\<( a' g' f' | e' d' e' f')\! | e'4\>( d') | c'2\! |
  e'4\>( d') | c'2\! | R2 | R2 |
  g'4\pp f'8( a') | g'4 r | g'4 f'8( a') | g'4 r |
  g'8\<( a' g' f' | e' d' e' f')\! | e'2\p\> | d'2 | c'2\pp\fermata |
  \bar "|."
}

lower = {
  \clef bass
  \key c \major
  \time 2/4
  <c-5 e-3>4-- <c d>8( f) | <c e>4-- r |
  <c e>4-- <c d>8( f) | <c e>4-- r |
  R2 | <f-4 a-2>2 | <g-3 c'-1>4( b-2) | <c-4 e-2 g-1>2 |
  R2 | <e-5 b-2>4( <a-3 c'-1> | <e b>4) r |
  <e-5 b-1>4\<( <a-4 cis'-2> | <bes-3 d'-1>4)\! r |
  <f-4 a-2>2~ | <f a>2 | <f-2 a-1>4( e-3 | a,4-5) r |
  <f-2 a-1>4( e) | <f a>4( e) | <f a>4( e) | R2 |
  <f-5 bes-2>4 <f a>8( c') | <f bes>2 |
  <e-3 bes-1>4 <d-4 g-2>8( bes-1) | <cis-5 a-1>4 r |
  <f-4 a-2>2 | <g-3 c'-1>2 | <g,-5 f-4>2 | <c e>2\fermata |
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
