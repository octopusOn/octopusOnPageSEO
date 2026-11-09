<?php

namespace Database\Seeders;

use Illuminate\Database\Seeder;

class DatabaseSeeder extends Seeder
{
    public function run(): void
    {
        $this->call([AdminSeeder::class, ContentSeeder::class, ProgramSeeder::class, ToolSeeder::class, LegalSeeder::class]);
    }
}
