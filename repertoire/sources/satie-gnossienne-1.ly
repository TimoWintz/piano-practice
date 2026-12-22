\version "2.24.0"

%% Gnossienne No. 1 (Erik Satie, 1890).
%% Based on the Editions Salabert (1913) edition typeset by Knute Snortum for
%% the Mutopia Project under CC BY-SA 4.0, barred in 4/4 with the left-hand
%% accompaniment on the lower staff for practice.

\header {
  title = "Gnossienne No. 1"
  composer = "Erik Satie"
  copyright = "CC BY-SA 4.0"
}

themeOneRH = {
  r4 c''8 ees'' d''4 c'' |
  \grace c''8 b'2 \grace c''8 b'2 |
  r4 c''8 ees'' d''4 c'' |
  \grace e''8 f''2 \grace e''8 f''2 |
  r4 c''8 ees'' d''4 c'' |
  \grace c''8 b'2 \grace aes'8 g'2 |
  \grace f'8 g'4 \grace f'8 g'2 ~ g'8 r |
  \grace aes'8 g'4 \grace g'8 f'4 ~ f'2 ~ |
  f'1 |
}

themeTwoRH = {
  \grace aes'8 bes'2 \grace aes'8 g'2 |
  \grace aes'8 bes'2 \grace aes'8 g'2 |
  \grace aes'8 g'4 \grace g'8 f'4 ~ f'2 ~ |
  f'1 |
}

themeThreeRH = {
  r8 c'' d'' e'' f'' g'' b'' g'' |
  f''4 \grace g''8 f''4 ~ f''2 |
  \grace g''8 f''2 \grace f''8 e''2 |
  \grace des''8 c''2 \grace c''8 b'2 |
  \grace aes'8 g'4 \grace g'8 f'4 ~ f'2 ~ |
  f'1 |
}

themeFourRH = {
  r4 c''8 ees'' d''4 c'' |
  \grace c''8 b'1 |
  r4 c''8 ees'' d''4 c'' |
  \grace e''8 f''1 |
}

themeOneLH = {
  f,4 <aes c' f'>2 <aes c' f'>4 |
  f,4 <aes c' f'>2 <aes c' f'>4 |
  f,4 <aes c' f'>2 <aes c' f'>4 |
  f,4 <aes c' f'>2 <aes c' f'>4 |
  f,4 <aes c' f'>2 <aes c' f'>4 |
  f,4 <aes c' f'>2 <aes c' f'>4 |
  c4 <ees g c'>2 <ees g c'>4 |
  f,4 <aes c' f'>2 <aes c'>4 |
  f,4 <aes c'>2 <aes c'>4 |
}

themeTwoLH = {
  bes,,4 <f bes des'>2 <f bes des'>4 |
  bes,,4 <f bes des'>2 <f bes des'>4 |
  f,4 <aes c' f'>2 <aes c'>4 |
  f,4 <aes c'>2 <aes c'>4 |
}

themeThreeLH = {
  f,4 <aes c' f'>2 <aes c' f'>4 |
  f,4 <aes c' f'>2 <aes c' f'>4 |
  f,4 <aes c' f'>2 <aes c' f'>4 |
  f,4 <aes c' f'>2 <aes c' f'>4 |
  f,4 <aes c' f'>2 <aes c'>4 |
  f,4 <aes c'>2 <aes c'>4 |
}

themeFourLH = {
  f,4 <aes c' f'>2 <aes c' f'>4 |
  f,4 <aes c' f'>2 <aes c' f'>4 |
  f,4 <aes c' f'>2 <aes c' f'>4 |
  f,4 <aes c' f'>2 <aes c' f'>4 |
}

upper = {
  \clef treble
  \key f \minor
  \time 4/4

  \repeat volta 2 { \themeOneRH }
  \repeat volta 2 { \themeTwoRH }
  \repeat volta 2 { \themeThreeRH }
  \repeat volta 2 { \themeTwoRH }
  \repeat volta 2 { \themeFourRH }
  \repeat volta 2 { \themeTwoRH }
  \repeat volta 2 { \themeThreeRH }
  \repeat volta 2 { \themeTwoRH }
  \bar "|."
}

lower = {
  \clef bass
  \key f \minor
  \time 4/4

  \repeat volta 2 { \themeOneLH }
  \repeat volta 2 { \themeTwoLH }
  \repeat volta 2 { \themeThreeLH }
  \repeat volta 2 { \themeTwoLH }
  \repeat volta 2 { \themeFourLH }
  \repeat volta 2 { \themeTwoLH }
  \repeat volta 2 { \themeThreeLH }
  \repeat volta 2 { \themeTwoLH }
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
  \unfoldRepeats {
    \new PianoStaff <<
      \new Staff = "upper" \upper
      \new Staff = "lower" \lower
    >>
  }
  \midi { \tempo 4 = 80 }
}
