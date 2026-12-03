\version "2.24.0"

%% Béla Bartók, For Children (Gyermekeknek), Book 1 no. III, on the
%% folk song "Elvesztettem páromat".
%% Transcribed for piano-practice from the first edition: Rozsnyai Károly,
%% Budapest, 1909 (plates R.K. 376-378), which is in the public domain. The
%% later revised edition (1945) is not used. This transcription is dedicated
%% to the public domain under CC0 1.0
%% (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "Elvesztettem páromat"
  subtitle = "For Children, book 1 no. 3"
  composer = "Béla Bartók"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key c \major
  \time 2/4
  \tempo "Andante"
  a'8-1\p_\markup { \italic dolce }( e''-5 e''-5 d''-4) | e''4( c''8 a') |
  a'8( e'' e'' d'') | e''4( c''8 a') |
  d''4( c''8 b' | a'4 b' | c''8-3) c''-3( b'-2) b'-2 |
  a'4-1 a'-1~ | a'2~ | a'2 |
  a'8( e'' e'' d'') | e''4( c''8 a') |
  a'8( e'' e'' d'') | e''4( c''8 a') |
  d''4( c''8 b' | a'4 b' | c''8)_\markup { \italic dim. } c''( b') b' |
  a'4 a'~ | a'2~\pp_\markup { \italic smorzando } | a'2~ | a'2~ |
  a'4 a'->~ | a'2~ | a'2~ | a'2 |
  \bar "|."
}

lower = {
  \clef treble
  \key c \major
  \time 2/4
  r4 <a-5 e'-2>( | <d'-3 fis'-1>2) | r4 <a e'>( | <d' fis'>2) |
  r4 <a e'>( | <d' fis'>2) | r4 <a e'>( |
  <d' fis'>2) | r4 <a e'>( | <d' fis'>2) |
  r4 <a e'>( | <d' fis'>4 <a e'>) | r4 <a e'>( | <d' fis'>4 <a e'>) |
  r4 <a e'>( | <d' fis'>4) <g-5 f'-1>( | <c'-3 e'-2>4) <g-5 d'-2>( | <a-4 e'-1>2) |
  r4 <a-5 e'-2>( | <d'-3 fis'-1>4 <a e'>) | <d' fis'>4( <a e'>) |
  <d' fis'>2~( | <d' fis'>2 | <a e'>2~ | <a e'>2) |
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
