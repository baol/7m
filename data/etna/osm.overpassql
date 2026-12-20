// The roads of the Etna window (SP92 from Zafferana Etnea to Rifugio Sapienza, with 1 km
// round it), as OpenStreetMap had them at the date below; sent to the Overpass API.
[out:json][timeout:180][date:"2026-12-20T08:37:04Z"];
(way[highway](37.660,14.975,37.745,15.135);way[railway](37.660,14.975,37.745,15.135);way[natural=coastline](37.660,14.975,37.745,15.135););
out tags geom;
