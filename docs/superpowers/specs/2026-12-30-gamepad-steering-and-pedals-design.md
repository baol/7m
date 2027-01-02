# The gamepad's steering and pedals

Design note, 30 December 2026. The stick and the triggers of a gamepad go by what the car in hand can
do. One law each: a curve times an end.

## The aim

- Every steering angle the car can use is within the stick's reach, and the angles that matter can be held.
- The same movement of the thumb means about the same thing in every car.
- Every figure is one a player understands: a share, a speed, a time.

## Approaches

| | What it is | For | Against |
| --- | --- | --- | --- |
| By speed | The whole stick is a share of full lock that falls in a straight line with the speed | Plain; leaves the tyres to the driver | The same table for every car |
| By grip | The whole stick is the angle of the car's best cornering at its speed | The same feel in every car | Holds back who wants to go past the grip |
| By force | The stick pulls on the steering wheel | Feels the tyres | The wheel gets lighter past the best angle, so a held stick runs away |

Decided on 30 December 2026: by grip with the driving aids on, by speed with them off.

## The car's figures

The car gives these figures (`Grip`), worked out in `car_grip.rs` from its weights, its tyres and its setup:

| Number | What it is |
| --- | --- |
| Best cornering | 0.98 of what the weaker axle holds in a steady bend on dry asphalt, with the load moved to the outer wheels |
| Slip | the front tyres' slip angle less the rear's at that cornering |
| Rear slip | the rear tyres' slip angle at that cornering |
| Turning | where the mass centre lies, the front tyres' side force for each degree of slip up to that cornering, and how hard the car is to turn |
| Second lock | the share of the pedal at which a second wheel would lock now, from the load, the side force and the ground of each wheel; the axle a pulled handbrake holds is left out, and while the driver steers a wheel that carries less than 7 % of the car's weight |

## The stick

`x` is the stick after its dead zone (5 % of the travel).

    angle = end * x^p        p = ln(half) / ln(0.5), so that half the stick gives `half`

| | End | Half |
| --- | --- | --- |
| Aids on | wheelbase * best cornering / speed², plus the slip (at least 1°); at most full lock | 44 % |
| Aids off | full lock at a standstill, 35 % of it at the car's top speed (`top_speed_kmh` in its file), a straight line in between | 15 % |

Against a slide the end opens by the angle the tail is out, up to full lock. The hands turn the steering wheel by half a turn in 0.23 s, out and back; that is the only
delay.

## Slides

Decided on 1 and 2 January 2027: with the aids on the stick decides how far the nose goes in and the tail comes out, and the steering holds the car there; a tick on the page, set to
begin with, switches it. The throttle is the driver's; a second tick, unset to begin with, eases it where the steering cannot hold the tail. With the aids off the driver countersteers.

### The slide asked for

    E = the stick's share, into the bend * the smaller of what the throttle pushes the tail out to and what the steering holds

E counts from the rear tyres' slip at their best. It is none with the stick let go or to the other side.

| The most | Where it comes from |
| --- | --- |
| The steering's: the angle of the bend at the grip left in a slide and the speed over the ground, what the front tyres slip more than the rear ones at their best, and a quarter of full lock | in a steady slide the front wheels point along their path, so they steer the bend's angle less E; three quarters of the lock are kept for catching |
| The throttle's: sin a = (what the rear wheels pull with this throttle - the drag of the front tyres and the air) / (what the rear tyres hold) | in a steady slide the rear tyres push straight across the path. The pull is limited by the inner wheel's load, the differential and the engine's power at this throttle; the grip is that of the ground under the car |

With the whole stick and the whole throttle on loose ground from 50 km/h la Scheggia is 19 degrees out after six seconds, la Visiera 18 and la Zeppa 35. A car with front-wheel drive holds none.

### Nose in, nose out

The stick's other way sets the same slide further in or out. Up and down count from 40 % of the travel, and wholly from 71 %.

| The stick | What is asked |
| --- | --- |
| Down, towards the driver | E rises to what the steering holds with no lock kept, whatever the throttle does, also with it shut and on the brake; the front tyres stay at their best until the tail is there |
| In the middle | E as above |
| Up | E falls to none, and with it the nose's going in first |

- In a drive of 2 January 2027 with a real gamepad the stick was over to one side for 108 s, and under 39 % up or down for 99 % of them. So 40 % is not meant, and the steering is the same to the bit.
- A stick moves in a circle: halfway between the side and up it is 71 % of each way. So 71 % is the end, and up to halfway round the stick still counts as wholly to the side.

Held slides, the whole stick and three quarters of the throttle for six seconds, degrees of the tail:

| | Down | Middle | Up |
| --- | --- | --- | --- |
| La Zeppa, dry, from 40 km/h | 41 | 29 | 10 |
| La Visiera, dry, from 30 km/h | 37 | 21 | 7 |
| La Scheggia, dry, from 20 km/h | 32 | 23 | 3 |
| La Zeppa, gravel, from 50 km/h | 40 | 29 | 18 |
| La Visiera, gravel, from 50 km/h | 35 | 25 | 20 |

### The steering

The nose goes in first: until the rear tyres are at their best the stick turns the wheels to where the front tyres are at theirs, for how fast the car turns already. They stay there for as long as the tail, were the wheels turned
back from now on, would still stop short of E. Then they come back, by as much as it would go too far, and once the tail is out they turn against the slide by what it is past the tyres' best, which keeps their direction along the path.

How far the tail still goes is reckoned on a car of two axles, in steps of 20 ms, the hands starting 0.1 s late: each axle holds its share of the cornering left in a slide, less the faster the rear wheels spin; the first step is put right by
the push measured now. What is further than E is caught, and with no slide asked for all that is past the tyres' best:

A driver who steadies a slide goes by how far the tail is out and how fast the car turns (the driver model of Edelmann, Plöchl and
Pfeffer, 2011, for cars held in a powerslide). Of all such steering the law takes the one that needs the least: it leaves the motion that dies
away by itself as it is, and makes the one that grows die away as fast as it grew (Kwakernaak and Sivan, "Linear Optimal Control Systems", 1972;
cited after Middleton and Braslavsky, 2000). On a car of two axles, the rear tyres past their best, that comes out as

    t      = how far the wheels are from the stick's angle / how fast this car's wheels turn + 0.1 s
    no slide asked for:
    slide  = tail + its rate * t + its push * t² / 3 - the rear tyres' slip at their best
    wheels = the stick's angle - (2 - k c) * slide - k * its rate

    a slide asked for:
    goes   = how far past the rear tyres' best the tail still goes, the wheels turned back from now on
    wheels = the stick's angle - how far past it is, at most E - (2 - k c) * (goes - E)

    c = C / (m V)      P = a C / I      d = c + a P / V      p = sqrt(d² / 4 + P) - d / 2
    K = (2 p + d + c) / P - (2 L - a) / V      k = K / (1 + c (K + L / V))

with the mass m, the yaw inertia I, the mass centre a behind the front axle, the wheelbase L, the front tyres' stiffness C and the speed V.

- 2 and K are for steering by how fast the car turns. The rate of the tail holds the bending of the path as well, and with it the front tyres' own
  force; 2 - k c and k are the same steering by that rate. With 2 and K the wheels would answer their own force, and under about 30 km/h
  run away with it in some cars.
- The shares are each car's own. Between 50 and 120 km/h k is 0.06 s (la Peperina) to 0.40 s (la Berta), and the slide counts 1.6 to 1.8 times.
- t is the switching line of an actuator with a limited speed: the wheels start back early enough to be straight when the tail is
  in. From the middle to the stop they take 0.32 s (la Scheggia) to 0.71 s (la Paciosa).

| Figure | Where it comes from |
| --- | --- |
| Tail | the rear tyres' slip angle now, from the physics |
| Its rate | how fast the car turns less how fast its path does; the path's from the forces felt sideways and forwards, level with the ground, so that braking counts and the car's lean does not |
| Its push | how fast the car's turning grows now: the change of its yaw rate in one step of the physics, 1 ms |
| t² / 3 | that push falls evenly to nothing by the time the wheels are back |
| The rear tyres' slip at their best, the shares | the car's own figures above |
| How fast the wheels turn | 1018 degrees of the steering wheel a second in every car, `steering.help_turns` in the gamepad's data file: 1.3 times the 783 (half a turn in 0.23 s) of the stick without the help. The factor was chosen by feel in a drive on 2 January 2027; it is 6 % more than the quickest driver below kept up for a second, and is kept up for as long as it takes. Measured: four test drivers in a double lane change at the limit reached 608 to 963 over a whole second, 790 in the mean, and 822 to 1340 over half of one (Forkenbrock and Elsasser, "An Assessment of Human Driver Steering Capability", DOT HS 809 875, 2005, table 5.4). From one slide into the other takes about a second |

- The push is measured. Two calculated ones came before it. The front tyres' pull alone, and then with the rear tyres' as well, took their force to
  grow evenly with their slip and the rear ones to be at their best. Thrown on a wet road la Peperina's front tyres slip 2 to 5 degrees, where they grip
  hardest, and push the tail out while the calculation has it pulled in: her tail went out to 78 degrees, with straight wheels to 29. What the car
  does already holds all its tyres, on any ground.
- Where the driver countersteers further, the driver's angle holds.
- A pull at the handbrake counts as half the throttle for 0.7 s, and the drive sets it no limit; held longer, the help rests. It also rests below 3 m/s forwards, so also backwards and at a standstill, and while no front wheel is on the ground:
  wheels turned in the air steer nothing and land turned.

### From one slide into the other

A driver who throws the stick over in a slide asks for the other one. The car turns fastest as it passes the middle, and the wheels, far against the old slide, have the
longest way back. So the side the tail is on now says too little. The law reckons how far it will swing out on the other side:

    in the middle = sqrt(its rate² + 2 * its push * how far out it still is)
    swings out to = in the middle * (T - the time to get there) + in the middle² / (2 * P')

    T  = how long the hands take to where the wheels hold the slide asked for there + 0.1 s (and, for the throttle, until the driven wheels have stopped spinning)
    P' = the rear tyres' grip left in a slide * their distance behind the mass centre / the yaw inertia

- As long as T is over before the car is in line, there is time yet and the wheels hold the old slide.
- Once it would swing out further than is asked for on that side, the wheels start back before the middle, and with its tick set the throttle shuts. From then on the other side counts.
- The stick still decides: the car goes into the other slide as far as it asks, and stays there.

In the second part of the way the front wheels point along their path, and only the grip of the rear tyres stops the car's turning.

### The throttle, with its own tick

Steering alone does not hold a powerful car: spinning wheels hold nothing sideways, and go on spinning after the throttle is shut, in first gear for most of a second. So the throttle
shuts over the 5 degrees past E, by where the tail will have gone when the wheels have stopped spinning, the front wheels are where they hold the slide, and the grip has stopped it:

    spins = what the wheels turn too fast * the inertia of the wheels and the engine in gear / (the ground's pull on them * their radius)
    over  = slide(T) + its rate at T² / (2 * P') - E

On the way to the other side the swing above takes the place of the first two. A tail that is out past E already and on its way in keeps the throttle shut until it is there.

A limit on the wheels' slip was tried in its place. The 0.12 that suits asphalt took half of the speed off a start on loose gravel (la Scheggia 14 km/h after five seconds, not 26).
A car whose rear wheels are not driven keeps its throttle: it pulls the tail in. A driver who countersteers has it as far out as the steering would hold the car for them with the stick
as far into the bend.

## The triggers

Each counts over its whole travel, and is one curve, as the stick's. Half the throttle's trigger gives 26 % of
its pedal, half the brake's 18 % of its end.

| Brake | End |
| --- | --- |
| Aids off | the whole pedal |
| Aids on | 93 % of the second lock; it eases off at once and follows a growing grip in 0.06 s |

Decided on 30 December 2026: with the aids one wheel may lock, two may not; in a bend a wheel under 7 % of the car's weight does not
count. It is the inner rear one. It locks at next to no pedal, and while it counted it kept the other three from braking.

Whether the car is in a bend goes by the stick: a car that brakes straight can pull aside by itself (il Camoscio with 0.45 g),
so its own forces do not tell the two apart. A straight stop stays as it was. When fewer than two wheels would be left to count,
over a crest or with the handbrake pulled, the hanging ones count too.

A finger on the touch screen goes the same way, without the dead zone and with an even throttle. The help with slides is the stick's alone.

## The page

Decided on 30 December 2026: the drawer's Controller tab shows the gamepad's page while a gamepad is chosen. It has the aids'
switch, a reset, the tick for the help with slides and thirteen values in four blocks, each beside the plot of its law with a dot at the present travel or speed.

| Block | Values |
| --- | --- |
| Helps with slides (with the aids on) | ticked |
| Eases the throttle in a slide (with the help) | not ticked |
| Steering | starts at 5 %; curve 15 % with the aids off, 44 % with them on, the one in use shown |
| Limit steering at higher speeds, for the aids off | most 100 % up to 0 %, least 35 % from 100 % of the car's top speed |
| Throttle | starts at 0 %, curve 26 %, max 100 % |
| Brake | starts at 0 %, curve 18 %, max 100 % |

"Curve" is what half the travel gives. "Max" takes its share off the pedal the law gives, so it never raises what the aids allow.
The plots draw the driving laws themselves.

## The files

The law is `controls/shaping/gamepad.rs`, what it needs of the car `car_grip.rs`, the page `gamepad_page.rs`. The page's values are in
`assets/controls/controller.json`; the rest are constants of the law, with their basis.

The page's values were chosen by driving, not derived: la Scheggia for eight minutes on the road from Tusa to Milianni, up to 175 km/h,
on 30 December 2026. The stick keeps a start of 5 %: at rest it stood up to 4.5 % off the middle in that drive's recording, and with the aids on
3.3 % would take the car about 0.7 m off a straight line in two seconds at 100 km/h (worked out from the law).

Decided on 30 December 2026: one plain curve for each plot; what an older game saved for the gamepad is not read.

## Checks

- Every car in the folder is driven by stick and triggers: one locked wheel at most with the aids in a straight stop, on dry, wet and loose ground;
  in a bend a second one only while the lighter of the two carries under 7 %; the whole stick corners at 85 % of the best or more, with the tick and without it, in la Berta and la Gipippa while the tail slides; half the stick keeps the tail under 15 degrees, la Berta's under 18 (`pad_drive_tests.rs`).
- With the tick, each car thrown 20 and 30 degrees across its way at 80 and 120 km/h, braked in a bend at 50, 80 and 120 km/h with half and the
  whole trigger, on four grounds, and landing across its way from half a metre up. A drive is worse if the tail goes more than 2 degrees further out on the side it went out than
  without the tick, or 5 degrees or more out to the other side. 51 of 680 are, and one of the 17 landings; the tests name them (Known limits). The rate of the tail adds up to what the tail does in a braked bend, the car leaning. Backwards and at a standstill the steering is the same
  to the bit but for the hands' speed.
- With the throttle's tick as well: with the whole stick and the whole throttle, right and left, from 12, 20, 28 and 50 km/h no car turns round on any of the four grounds; 70 % of the stick holds a smaller slide; two seconds after the stick is let go with the throttle open the tail is less than 5 degrees out (la Scheggia, la Visiera, la Zeppa on a wet road). Three short pulls at the
  handbrake as in a recorded drive (0.42 to 0.65 s) are slides of 13 to 19 degrees in la Scheggia, and a held one turns her by 164 degrees in four seconds.
- From one slide into the other: three swings of a recorded drive, stick and throttle as the driver had them, and every car out of a slide of 2.5 seconds on three grounds at 20, 35 and 80 km/h, the throttle open or let go
  for 0.35 s. With the throttle's tick no tail goes past 60 degrees to either side; the three are held without it too.
- The stick's push down takes the tail further out and its push up less far, from the gamepad's own axis to the slide asked for and in six slides held for six seconds; a stick that strays changes nothing, to the bit.
- Rolling backwards the steering opens on the side against the slide, and one wheel at most locks with the aids.
- The keyboard's and the wheel's records stay the same to the bit.

## Known limits

Driven on 2 January 2027, seventeen cars, the greatest angle of the tail. Both ticks are set where nothing else is said; thrown, braked and landing the throttle is shut, and the second changes nothing.

| 680 drives | Without the tick | With it |
| --- | --- | --- |
| Thrown, dry, wet, loose, gravel | 51, 30, 30, 30 | 29, 30, 30, 30 |
| Braked in a bend, dry, wet, loose, gravel | 76, 76, 79, 69 | 23, 26, 21, 23 |
| Drives with the tail more than 40 degrees out | 73 | 0 |
| La Gipippa, loose, thrown 30 degrees at 120 km/h, to the other side | 4 | 5 |
| La Peperina, landing from half a metre at 80 km/h | 59 | 31, and 7 to the other side |

These drives go to the right, and so do the tests'. To the left, driven once, none of the 272 thrown is worse and 68 of the 408 braked are, by up to 15 degrees and at most 23 in all; none goes past 40 with the tick, 49 without it.

In 50 of the braked drives the tail is 2 to 14 degrees further out with the tick, 21 at most, and never more than 1 to the other side. In 28 the stick held over before has brought the nose in, and the tail is
more than 2 degrees further out already when the brake comes. In the other 22 it starts within 2 degrees of where it is without and goes 2 to 6 further out under the brake. In la Zeppa's on a wet road at 50 km/h the stick alone has the front tyres past their best; turned back they hold, and
the car goes on turning into the bend.

**A replay with a finger.** With the thumb lifted and a pedal held a drive's recording says that a gamepad steers, so a replay steers that part with the help.

**A slide can go on with the stick let go.** With the rear tyres past their best at speed the help holds the tail and does not bring it in: after a push of the whole stick for 0.3 to 1 s at 80 to 130 km/h la Berta stays 14 to 16 degrees out on dry asphalt, la Visiera
10 to 15 on wet asphalt and gravel, la Cassapanca 14 and la Zeppa 9 to 11 on loose ground; la Gipippa 5 to 10 on dry and wet asphalt after 0.3 s at 110 km/h; la Paciosa, il Soffione and la Scheggia 5 to 8 on loose ground. Of 1,224 such
pushes 76 still had the tail more than 5 degrees out five seconds later, and no car turned round. Of six such drives looked at closely five were still out 2.4 seconds after the push; with the tick taken out then, all five slid on to 27 to 87 degrees. A third of the stick
against it ends the slide within four seconds in every one; the throttle shut ends it within four seconds on loose ground and gravel, and takes longer on asphalt.

What the steering alone cannot hold is a car whose rear wheels are kept spinning: they have no grip left sideways. With the throttle the driver's, drives in which the tail goes more than 60 degrees out:

| | Turned round |
| --- | --- |
| The whole stick and the whole throttle for six seconds, right and left, from 13 speeds between 8 and 80 km/h, 1,768 drives of seventeen cars | 85, all from 35 km/h or less: la Visiera 21 each way, la Zeppa 15 to the right and 17 to the left, la Paciosa 6 and il Soffione 5, to the left alone |
| The same with the throttle's tick | 0 |
| A short pull at the handbrake, 0.42 to 0.66 s at 62 to 88 km/h, the stick held, right and left, 408 drives | 29: il Camoscio 17, la Peperina 6, la Codamozza 4, la Paciosa 2, to the left alone |
| Bends and swings from one slide into the other, 888 drives of la Zeppa, la Visiera, la Scheggia and la Berta on dry asphalt and gravel, the stick in the middle | 46, with hands at 783 degrees a second 89 |
| The same, the stick down | 70 |
| The same, the stick up | 47 |

Right and left differ because the driver sits off the middle: with the driver on the other seat il Soffione's five turn to the right, from the same speeds on the same grounds, and la Zeppa's and la Visiera's sides change places but for one drive or two. La Paciosa
then turns round neither way: what else is unequal in her was not looked at.

On dry asphalt la Zeppa holds a slide with the throttle held still at half the pedal or more when she goes in at 20 to 40 km/h: 29 to 39 degrees on a radius of 15 to 23 m, and 40 to 43 on 13 to 21 m with the stick down. From 12 km/h she drives a circle of 4 m with the tail 10 degrees out.

Two choices, each tried the other way:

- Without the early start of 0.1 s 71 of the 408 short pulls and 136 of the 1,768 drives turn round, but la Peperina swings 2 degrees to the other side as she lands, not 7.
- With half the lock kept and not three quarters slides are held 4 to 10 degrees further out, and 44 of the short pulls and 97 of the drives turn round, la Scheggia's on a wet road from 60 km/h on among them.

With the whole stick held for five seconds at 50, 80 and 100 km/h on dry asphalt la Berta's tail goes 19 degrees out with the tick (76 without) and la Gipippa's 21 (87). On the other grounds the furthest is la Piera's on a wet road at 50 km/h, 46 degrees (12 without), a slide
she is asked for with the throttle that holds the speed; the next is 32. Without the tick some go past 80.

Not driven: a slide that crosses 3 m/s without the brake, a hit, which shows in the push for a few milliseconds, and a handbrake let go with the tail out.

Measured on 30 December 2026 in la Scheggia: the whole stick for 0.3 s, then let go, driving aids on. The yaw rate swings back by up
to 33 % of the first swing at 200 km/h (20 % in the game before), and dies out; up to 170 km/h by less than 25 %.

## Assumed

For catching a slide: the rear tyres' side force no longer grows with the slide; the front tyres' stiffness is their force at the best cornering over the
slip it takes; the tail goes on as fast as now while the wheels come back, but for the push, which falls evenly to nothing; the four wheels share the unsprung mass evenly; 3 m/s is a choice.
For holding one: the engine turns at the speed of the wheels as they begin to spin, in the gear the car is in; all four driven wheels pull alike; the wheels turn 1.15 times as fast as the car goes; the tyres' force in a slide is read 25 degrees past their best; on the way out a tyre's force grows as a quarter of a sine up to its best slip, as stiff forwards as sideways, and the wheels spin on as now; the engine's braking is
left out of the time the wheels spin on (straight on a wet road they stop in half of it). Choices: the hands' factor of 1.3, 40 % and 71 % of the stick's travel, three quarters of the lock kept, 0.1 s, 0.7 s and half the throttle for a pull, and 5 degrees. On the way to the other side: the push stays as it is until the car is in line, and the turning is then stopped by the rear tyres' grip alone.
0.98 of the axle's cornering; 7 % of the weight, about what the inner rear wheel carries at most as it locks in a bend; a wheel counts as locked beyond a slip of -0.25; 93 %, 0.06 s and 1° were chosen by driving and by
the scripted stops; the brake with aids never goes below 3 % of the pedal.

## Non-goals

The car's physics; the keyboard's and the wheel's feel; bindings of a gamepad's buttons; anti-lock brakes,
traction control and stability control, which are a car's equipment and belong to its setup, for every device.
