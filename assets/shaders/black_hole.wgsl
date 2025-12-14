struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
};

struct BlackHoleMaterial {
    params: vec4<f32>, // xyz: camera_position, w: time
};

@group(2) @binding(0) var<uniform> material: BlackHoleMaterial;

// Physical Constants
const RS: f32 = 3.0;          // Schwarzschild Radius
const DISK_INNER: f32 = 4.0;  // ISCO (Innermost Stable Circular Orbit) approximation
const DISK_OUTER: f32 = 22.0; 

// Gradient mapping for accretion disk temperature
fn heatPalette(t: f32) -> vec3<f32> {
    let col1 = vec3<f32>(0.1, 0.0, 0.0); 
    let col2 = vec3<f32>(1.0, 0.1, 0.0); 
    let col3 = vec3<f32>(1.0, 0.8, 0.2); 
    let col4 = vec3<f32>(1.0, 1.0, 1.0); 

    var col = mix(col1, col2, smoothstep(0.0, 0.33, t));
    col = mix(col, col3, smoothstep(0.33, 0.66, t));
    col = mix(col, col4, smoothstep(0.66, 1.0, t));
    return col;
}

fn hash(p: vec3<f32>) -> f32 {
    let p3 = fract(p * vec3<f32>(0.1031, 0.1030, 0.0973));
    let d = dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z + d);
}

// Procedural volumetric noise with rotation
fn gasNoise(p: vec3<f32>, t: f32) -> f32 {
    let angle = atan2(p.z, p.x);
    let r = length(p.xz);

    let coords1 = vec3<f32>(r * 2.0, angle * 3.0 + t * 0.5, t * 0.1);
    let noise1 = hash(coords1);

    let coords2 = vec3<f32>(r * 5.0, angle * 7.0 + t * 1.2, t * 0.3);
    let noise2 = hash(coords2);

    let base = noise1 * 0.6 + noise2 * 0.4;
    let rings = smoothstep(0.3, 0.7, sin(r * 15.0 - t * 2.0) * 0.5 + 0.5);
    
    return base * rings;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let cam_pos = material.params.xyz;
    let time = material.params.w;
    
    // Ray Setup
    let ro = cam_pos;
    let rd = normalize(in.world_position.xyz - cam_pos);

    var p = ro;
    var dir = rd;
    
    var col = vec3<f32>(0.0);
    var transmittance = 1.0;

    let steps = 500; 
    let step_size = 0.4;

    // Raymarching Loop
    for (var i = 0; i < steps; i++) {
        let r = length(p);

        if (r > 100.0 && i > 10) { break; } // Optimization

        // Event Horizon Collision
        if (r < RS) {
            col = vec3<f32>(0.0);
            transmittance = 0.0;
            break;
        }

        // Gravitational Lensing Approximation
        // Deflection angle is inversely proportional to distance squared
        let bend = 3.5 * (1.0 / (r * r + 0.1));
        let to_center = normalize(-p);
        dir = normalize(dir + to_center * bend * step_size);
        p += dir * step_size;

        // Volumetric Rendering of Accretion Disk
        let disk_h = 0.5 * (r / DISK_OUTER);
        
        if (abs(p.y) < disk_h && r > DISK_INNER && r < DISK_OUTER) {
            let density = gasNoise(p, time);
            
            // Soft clipping at boundaries
            let fade = smoothstep(DISK_INNER, DISK_INNER + 1.0, r) * (1.0 - smoothstep(DISK_OUTER - 2.0, DISK_OUTER, r));
            let v_fade = 1.0 - abs(p.y) / disk_h;
            let final_density = density * fade * v_fade;

            if (final_density > 0.01) {
                // Relativistic Doppler Beaming
                // Calculates intensity shift based on velocity vector relative to viewer
                let vel = normalize(vec3<f32>(-p.z, 0.0, p.x));
                let doppler = dot(vel, -rd);
                let shift = 1.0 + doppler * 0.5;

                // Temperature mapping
                let heat = 1.0 - smoothstep(DISK_INNER, DISK_OUTER, r);
                var glow = heatPalette(heat);

                // Apply Redshift/Blueshift and Beaming Intensity
                glow.r *= (1.0 / shift);
                glow.b *= shift;
                let intensity = final_density * pow(shift, 3.0) * 25.0;

                // Accumulate Light
                col += glow * intensity * transmittance * step_size;
                transmittance *= 0.95;
            }
        }
    }

    // Background Stars
    if (transmittance > 0.0) {
        // Floor direction to stabilize grid against floating point jitter
        let discrete_dir = floor(rd * 600.0);
        let star_val = hash(discrete_dir);

        if (star_val > 0.9998) {
            col += vec3<f32>(2.0) * transmittance;
        }
    }

    // ACES Tone Mapping & Gamma Correction
    col = vec3<f32>(1.0) - exp(-col * 2.0);
    col = pow(col, vec3<f32>(1.0 / 2.2));

    return vec4<f32>(col, 1.0);
}