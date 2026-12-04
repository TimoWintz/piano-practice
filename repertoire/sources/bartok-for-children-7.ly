\version "2.24.0"

%% Béla Bartók, For Children (Gyermekeknek), Book 1 no. VII, on the
%% folk song "Keresd meg a tűt".
%% Transcribed for piano-practice from the first edition: Rozsnyai Károly,
%% Budapest, 1909 (plates R.K. 376-378), which is in the public domain. The
%% later revised edition (1945) is not used. This transcription is dedicated
%% to the public domain under CC0 1.0
%% In bar 12 the first edition prints an E4 in brackets on top of the left
%% hand's chord, for hands that can reach it; it is left out here.

\header {
  title = "Keresd meg a tűt"
  subtitle = "For Children, book 1 no. 7"
  composer = "Béla Bartók"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key c \major
  \time 2/4
  \tempo "Andante grazioso"
  c''8-4--\p\< c''-3( e''-5 c''-3 | g'2-1)\! | c''8-4--\< c''( e'' c'' | g'2)\! |
  f''8-4-- f''-3( a''-5 f'' | e''-2--)\< e''-3( g'' e'' | d''-2--) d''-3( f'' d'' | c''2)\! |
  c''8-1--\p c''-3(_\markup { \italic cresc. } e'' c'' | g'2) | c''8-4-- c''-3(\< e'' c'' | g'2)\! |
  f''8--\mf f''(_\markup { \italic dim. } a'' f'' | e''--) e''( g'' e'' | d''--) d''( f'' d'' | c''2\p) |
  \bar "|."
}

lower = {
  \clef treble
  \key c \major
  \time 2/4
  r4 <c'-5 e'-3 g'-1>8 r | <c'-4 d'-3 f'-1>4( b-5) |
  r4 <c'-5 e'-3 g'-1>8 r | <c'-5 d'-4 f'-2>4( <e'-3 bes'-1>) |
  r4 <c'-5 f'-3 a'-1>4( | <c'-2 g'-1 b'>4) <c'-5 e'-4 g'-2>( | <c'-3 f'-1 a'>4) <c'-5 d'-4 f'-2>-- |
  <f'-3 a'-1>4( <e'-4 g'-2>) \clef bass |
  r4 <a-4 c'-2 fis'-1>( | <g-5 c'-3 e'-1>2) | r4 <a-3 c'-2 fis'-1>( | <e-5 b-2>2) |
  r4 <d-5 b-1>( | <e-4 gis-2>4-.) <c-5 bes-1>( | <f-2 a-1>4-.) <g-5 b-3>8( f'-1--) | <c'-4 e'-2>2 |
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
